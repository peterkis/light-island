//! A one-use blank render target. It is created *after* dropping a user
//! window. No old root, input state, session, task or report is reusable.
use super::{handle, options, Pane};
use crate::{
    business_wire::Tool,
    model::Session,
    native::{self, Placement},
};
use gpui_kit::{div, prelude::*, AnyWindowHandle, AsyncApp, Context, Entity, Window};

struct Mount(Option<Entity<Pane>>);
impl Render for Mount {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div().size_full().children(self.0.clone())
    }
}

pub(super) struct Target {
    handle: AnyWindowHandle,
    mount: Entity<Mount>,
    frame: Placement,
}

impl Target {
    pub fn id(&self) -> gpui_kit::WindowId {
        self.handle.window_id()
    }
    pub async fn prepare(tool: Tool, frame: Placement, cx: &mut AsyncApp) -> Option<Self> {
        let launch = cx.update(|cx| {
            let mut opts = options(tool, cx);
            opts.show = false;
            opts.titlebar.as_mut()?.title = Some("".into());
            Some(gpui_kit::open_window(opts, cx, move |_, cx| {
                cx.new(|_| Mount(None))
            }))
        })?;
        let (window, mount) = launch.await.ok()?;
        let hwnd = window.update(cx, |_, window, _| handle(window)).ok()?;
        if !frame.position_hidden(hwnd as _) {
            let _ = window.update(cx, |_, window, _| window.remove_window());
            return None;
        }
        Some(Self {
            handle: window,
            mount,
            frame,
        })
    }

    pub fn bind(
        self,
        tool: Tool,
        request: u64,
        reduced: bool,
        cx: &mut AsyncApp,
    ) -> Option<(AnyWindowHandle, Entity<Pane>)> {
        let view = self
            .handle
            .update(cx, |_, window, cx| {
                if !self.frame.matches_hidden(handle(window) as _) {
                    window.remove_window();
                    return None;
                }
                window.set_window_title(native::title(tool));
                let view = cx.new(|cx| Pane::new(Session::new(tool, request, reduced), window, cx));
                self.mount.update(cx, |mount, cx| {
                    mount.0 = Some(view.clone());
                    cx.notify();
                });
                // Just as in GPUI's initial window open, install the real
                // editor and its dispatch tree before allowing foreground input.
                window.draw(cx).clear(cx);
                Some(view)
            })
            .ok()??;
        Some((self.handle, view))
    }
}
