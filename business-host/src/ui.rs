//! The entire business process owns one GPUI application. Requests are
//! serialized across the async open so a cold-start burst can't create
//! duplicate windows. The idle timer is owned by the island, not the views.
mod ask;
mod pane;
mod results;
mod standby;
use self::pane::Pane;
use crate::{
    business_wire::{Backend, Command, Signal, Tool, VERSION},
    model::{target, Session},
    native, send,
};
use gpui_kit::{
    component::{self, Theme, ThemeMode},
    prelude::*,
    px, size, AnyWindowHandle, App, AsyncApp, Bounds, Entity, QuitMode, TitlebarOptions, Window,
    WindowBounds, WindowOptions,
};
use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use std::{cell::RefCell, rc::Rc};

#[derive(Clone)]
struct Entry {
    id: u64,
    handle: AnyWindowHandle,
    view: Entity<Pane>,
    placement: Option<native::Placement>,
}

#[derive(Default)]
struct Registry {
    active: [Option<Entry>; Tool::ALL.len()],
    empty: [Option<standby::Target>; Tool::ALL.len()],
    pending: std::collections::VecDeque<(Tool, native::Placement)>,
    epoch: u64,
}
#[derive(Clone, Default)]
struct Windows(Rc<RefCell<Registry>>);

enum Work {
    User(Command),
    Prepare(u64),
}

fn schedule(cx: &App, tx: &async_channel::Sender<Work>, epoch: u64, delay: u64) {
    let queue = tx.clone();
    cx.spawn(async move |cx| {
        cx.background_executor()
            .timer(std::time::Duration::from_millis(delay))
            .await;
        let _ = queue.try_send(Work::Prepare(epoch));
    })
    .detach();
}

impl Windows {
    fn get(&self, tool: Tool) -> Option<Entry> {
        self.0.borrow().active[tool.index()].clone()
    }

    fn observe_close(&self, cx: &mut App, tx: async_channel::Sender<Work>) {
        let registry = self.clone();
        cx.on_window_closed(move |cx, id| {
            let mut slots = registry.0.borrow_mut();
            for tool in Tool::ALL {
                let index = tool.index();
                if slots.empty[index].take_if(|t| t.id() == id).is_some() {
                    return;
                }
                if let Some(view) =
                    slots.active[index].take_if(|entry| entry.handle.window_id() == id)
                {
                    let window = view.id;
                    let placement = view.placement;
                    drop(view);
                    send(Signal::Closed { tool, window });
                    if let Some(placement) = placement {
                        slots.pending.push_back((tool, placement));
                    }
                    if slots.active.iter().all(Option::is_none) && !slots.pending.is_empty() {
                        slots.epoch += 1;
                        schedule(cx, &tx, slots.epoch, 15);
                    }
                    return;
                }
            }
        })
        .detach();
    }

    async fn prepare(&self, epoch: u64, tx: &async_channel::Sender<Work>, cx: &mut AsyncApp) {
        let next = {
            let mut slots = self.0.borrow_mut();
            if slots.epoch != epoch || slots.active.iter().any(Option::is_some) {
                return;
            }
            slots.pending.pop_front()
        };
        if let Some((tool, frame)) = next {
            let prepared = standby::Target::prepare(tool, frame, cx).await;
            self.0.borrow_mut().empty[tool.index()] = prepared;
            if !self.0.borrow().pending.is_empty() {
                cx.update(|cx| schedule(cx, tx, epoch, 180));
            }
        }
    }

    async fn show(&self, tool: Tool, request: u64, reduced: bool, cx: &mut AsyncApp) {
        let start = std::time::Instant::now();
        let spare = {
            let mut slots = self.0.borrow_mut();
            slots.epoch += 1;
            slots.pending.retain(|(key, _)| *key != tool);
            slots.empty[tool.index()].take()
        };
        let mut prepared = false;
        let entry = if let Some(v) = self.get(tool) {
            v
        } else {
            let (handle, view) =
                if let Some(bound) = spare.and_then(|s| s.bind(tool, request, reduced, cx)) {
                    prepared = true;
                    bound
                } else {
                    let open = cx.update(|cx| {
                        let options = options(tool, cx);
                        gpui_kit::open_window(options, cx, move |window, cx| {
                            cx.new(|cx| Pane::new(Session::new(tool, request, reduced), window, cx))
                        })
                    });
                    let Ok(pair) = open.await else {
                        graphics_error()
                    };
                    pair
                };
            let entry = Entry {
                id: request,
                handle,
                view,
                placement: None,
            };
            self.0.borrow_mut().active[tool.index()] = Some(entry.clone());
            entry
        };
        let opening = start.elapsed().as_micros() as usize;
        let result = entry.handle.update(cx, |_, window, cx| {
            if !window.gpu_specs().is_some_and(|s| !s.is_software_emulated) {
                graphics_error();
            }
            let hwnd = handle(window);
            entry.view.update(cx, |pane, cx| {
                pane.present(entry.id == request, reduced, window, cx)
            });
            if entry.id == request {
                if let Some(live) = self.0.borrow_mut().active[tool.index()].as_mut() {
                    live.placement = native::Placement::read(hwnd as _);
                }
            }
            if crate::qa() {
                native::property(hwnd as _, "Prepared", prepared as usize);
                native::property(hwnd as _, "BuildUs", opening);
                native::property(hwnd as _, "ReadyUs", start.elapsed().as_micros() as usize);
            }
            send(Signal::Opened {
                tool,
                request,
                window: entry.id,
                handle: hwnd,
                backend: Backend::Gpu,
            });
        });
        if result.is_err() {
            self.0.borrow_mut().active[tool.index()] = None;
            // A close may be processed between the system window creation
            // and GPUI returning its handle. Do not leave a pending request.
            send(Signal::Opened {
                tool,
                request,
                window: entry.id,
                handle: 0,
                backend: Backend::Gpu,
            });
            send(Signal::Closed {
                tool,
                window: entry.id,
            });
        }
    }
    fn dispatch(&self, tool: Tool, message: Command, cx: &mut AsyncApp) {
        let Some(entry) = self.get(tool) else {
            return;
        };
        let _ = entry.handle.update(cx, |_, window, cx| {
            if let Command::Dismiss { window: id, .. } = message {
                if entry.id == id {
                    if let Some(live) = self.0.borrow_mut().active[tool.index()].as_mut() {
                        live.placement = None;
                    }
                    window.remove_window();
                }
            } else {
                entry
                    .view
                    .update(cx, |pane, cx| pane.receive(message, window, cx));
            }
        });
    }
}

fn graphics_error() -> ! {
    // The parent recovers the *request* once via the Win32 path. There
    // is no serialization or replay of any previous session's data.
    std::process::exit(5)
}

fn handle(window: &Window) -> usize {
    match HasWindowHandle::window_handle(window).map(|h| h.as_raw()) {
        Ok(RawWindowHandle::Win32(h)) => h.hwnd.get() as usize,
        _ => graphics_error(),
    }
}
fn options(tool: Tool, cx: &App) -> WindowOptions {
    let (width, height, min_width, min_height) = match tool {
        Tool::Ask => (704., 536., 510., 430.),
        Tool::Reports => (952., 644., 762., 490.),
    };
    let bounds = Bounds::centered(None, size(px(width), px(height)), cx);
    WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(bounds)),
        window_min_size: Some(size(px(min_width), px(min_height))),
        titlebar: Some(TitlebarOptions {
            title: Some(native::title(tool).into()),
            ..Default::default()
        }),
        focus: false,
        ..Default::default()
    }
}
pub fn run(simulate_loss: bool) {
    let (tx, rx) = async_channel::bounded(24);
    let input = tx.clone();
    crate::reader(move |cmd| input.try_send(Work::User(cmd)).is_ok());
    gpui_kit::application()
        .with_quit_mode(QuitMode::Explicit)
        .with_assets(gpui_kit::assets::AllAssets)
        .run(move |cx| {
            gpui_kit::init(cx);
            component::set_locale("zh-CN");
            Theme::change(ThemeMode::Light, None, cx);
            Theme::update(cx, |theme| {
                theme.font_family = "Microsoft YaHei UI".into();
                theme.primary = gpui_kit::rgb(pane::TEAL).into();
                theme.primary_hover = gpui_kit::rgb(0x08695e).into();
                theme.primary_active = gpui_kit::rgb(0x085849).into();
                theme.primary_foreground = gpui_kit::rgb(pane::PAPER).into();
                theme.ring = gpui_kit::rgb(0x55a597).into();
                theme.scrollbar_mode = component::scroll::ScrollbarMode::Always;
            });
            let windows = Windows::default();
            windows.observe_close(cx, tx.clone());
            cx.spawn(async move |cx| {
                let mut first = true;
                while let Ok(work) = rx.recv().await {
                    let message = match work {
                        Work::Prepare(epoch) => {
                            windows.prepare(epoch, &tx, cx).await;
                            continue;
                        }
                        Work::User(cmd) => cmd,
                    };
                    let Some(tool) = target(&message) else {
                        break;
                    };
                    if let Command::Show {
                        request, reduced, ..
                    } = message
                    {
                        if simulate_loss && !first {
                            graphics_error();
                        }
                        first = false;
                        windows.show(tool, request, reduced, cx).await;
                    } else {
                        windows.dispatch(tool, message, cx);
                    }
                }
                cx.update(|cx| cx.quit());
            })
            .detach();
            send(Signal::Ready { version: VERSION });
        });
}
