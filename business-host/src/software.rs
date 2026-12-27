//! A fresh Win32 process is the fallback when the adapter is absent or
//! GPUI cannot start. It shares all request, cancellation and expiry rules
//! with the Kit views and never constructs a graphics application.
mod controls;
use self::controls::{Controls, Form};
use crate::{
    business_wire::{Backend, Command, Signal, Tool, VERSION},
    model::{target, Session},
    native, send,
};
use std::{
    cell::RefCell,
    ptr::null_mut,
    sync::mpsc::{sync_channel, Receiver},
};
use windows_sys::{
    core::w,
    Win32::{
        Foundation::{HWND, LPARAM, LRESULT, WPARAM},
        Graphics::Gdi::COLOR_WINDOW,
        System::LibraryLoader::GetModuleHandleW,
        UI::{HiDpi::*, Input::KeyboardAndMouse::*, WindowsAndMessaging::*},
    },
};

const CLASS: *const u16 = w!("Samewave.Business.Compatible");
const COMMAND: u32 = WM_APP + 77;
const REFLOW: u32 = WM_APP + 78;
const MASK: u32 = WM_APP + 79;
thread_local! {
    static DESKTOP:RefCell<Desktop>=RefCell::new(Desktop::default());
}
#[derive(Default)]
struct Desktop {
    inbox: Option<Receiver<Command>>,
    windows: [Option<Form>; Tool::ALL.len()],
    // Only brand-new controls for explicitly closed tools. No Form,
    // editor content, read session or previous window can enter this list.
    prepared: [Option<Controls>; Tool::ALL.len()],
    requested: std::collections::VecDeque<usize>,
    dispatcher: usize,
}
impl Desktop {
    fn command(&mut self, cmd: Command) {
        let Some(tool) = target(&cmd) else {
            for window in &mut self.windows {
                window.take();
            }
            self.prepared = Default::default();
            // SAFETY: This only ends our own thread's message loop.
            unsafe {
                PostQuitMessage(0);
            }
            return;
        };
        let slot = &mut self.windows[tool.index()];
        match cmd {
            Command::Show {
                request, reduced, ..
            } => {
                let start = std::time::Instant::now();
                let first = slot.is_none();
                let index = tool.index();
                self.requested.retain(|&n| n != index);
                if self.prepared[index]
                    .as_ref()
                    .is_some_and(|controls| !controls.usable())
                {
                    self.prepared[index] = None;
                }
                let ready = self.prepared[index].is_some();
                let view = slot.get_or_insert_with(|| {
                    let controls = self.prepared[tool.index()]
                        .take()
                        .unwrap_or_else(|| Controls::empty(tool));
                    Form::open(Session::new(tool, request, reduced), controls)
                });
                view.session.reduced = reduced;
                if first {
                    view.render(false);
                }
                let opening = start.elapsed().as_micros() as usize;
                if native::activate(view.controls.hwnd, first) {
                    view.focus();
                }
                if first {
                    view.diagnose();
                } else {
                    view.render(false);
                }
                if crate::qa() {
                    native::property(view.controls.hwnd, "Prepared", ready as usize);
                    native::property(view.controls.hwnd, "BuildUs", opening);
                    native::property(
                        view.controls.hwnd,
                        "ReadyUs",
                        start.elapsed().as_micros() as usize,
                    );
                }
                send(Signal::Opened {
                    tool,
                    request,
                    window: view.session.id,
                    handle: view.controls.hwnd as usize,
                    backend: Backend::Software,
                });
            }
            Command::Dismiss { window, .. } => {
                if slot.as_ref().is_some_and(|v| v.session.id == window) {
                    close(slot);
                }
            }
            _ => {
                if let Some(v) = slot.as_mut() {
                    v.receive(cmd);
                }
            }
        }
    }
    fn prepare_after_close(&self, delay: u32) {
        if self.windows.iter().all(Option::is_none) && !self.requested.is_empty() {
            // SAFETY: the UI thread owns the message-only dispatcher. If
            // timer allocation fails the next open creates controls normally.
            unsafe {
                SetTimer(self.dispatcher as _, 1, delay, None);
            }
        }
    }
    fn message(&mut self, hwnd: HWND, msg: u32, w: WPARAM, l: LPARAM) -> bool {
        if msg == COMMAND {
            while let Some(cmd) = self.inbox.as_ref().and_then(|q| q.try_recv().ok()) {
                self.command(cmd);
            }
            return true;
        }
        if msg == WM_TIMER && self.dispatcher == hwnd as usize && w > 0 {
            // A one-shot timer on the message-only window allows Quit to
            // win when the configured warm period is zero.
            unsafe {
                KillTimer(hwnd, w);
            }
            // Never delay an active stream or reader. Prepare at most one
            // shell per turn so an intervening Show or Quit goes first.
            if self.windows.iter().all(Option::is_none) {
                if let Some(index) = self.requested.pop_front() {
                    self.prepared[index] = Some(Controls::empty(Tool::ALL[index]));
                    self.prepare_after_close(180);
                }
            }
            return true;
        }
        if msg == WM_CLOSE {
            if let Some(shell) = self
                .prepared
                .iter_mut()
                .find(|w| w.as_ref().is_some_and(|v| v.hwnd == hwnd))
            {
                shell.take();
                return true;
            }
        }
        let Some(slot) = self
            .windows
            .iter_mut()
            .find(|s| s.as_ref().is_some_and(|v| v.controls.hwnd == hwnd))
        else {
            return false;
        };
        let Some(form) = slot.as_mut() else {
            return false;
        };
        match msg {
            WM_CLOSE => {
                let index = form.session.tool().index();
                close(slot);
                self.requested.push_back(index);
                self.prepare_after_close(15);
            }
            WM_TIMER => {
                form.session.step();
                form.render(false);
            }
            WM_SETFOCUS => form.focus(),
            MASK => {
                form.session.mask();
                form.render(false);
            }
            REFLOW => form.controls.layout(),
            WM_COMMAND => form.changed((w & 0xffff) as i32, (w >> 16) as u32, l as HWND),
            _ => return false,
        }
        true
    }
    fn key(&mut self, msg: &MSG) -> bool {
        if !matches!(msg.message, WM_KEYDOWN | WM_MOUSEWHEEL | WM_MOUSEHWHEEL) {
            return false;
        }
        // SAFETY: all HWNDs are owned by this thread, only react to messages
        // directed to one of the two forms (or one of its child controls).
        unsafe {
            let h = GetAncestor(msg.hwnd, GA_ROOT);
            let Some(form) = self
                .windows
                .iter_mut()
                .flatten()
                .find(|v| v.controls.hwnd == h)
            else {
                return false;
            };
            // Windows delivers Ctrl before it recognizes Ctrl+Alt+L as
            // a global shortcut. A modifier is not a reading gesture.
            if msg.message != WM_KEYDOWN {
                form.session.interact();
                return false;
            }
            let ctrl = GetKeyState(VK_CONTROL as i32) < 0;
            match msg.wParam as u16 {
                VK_W if ctrl => {
                    PostMessageW(h, WM_CLOSE, 0, 0);
                }
                VK_L if ctrl => form.focus(),
                VK_ESCAPE => {
                    if form.session.cancel() {
                        form.render(false);
                    } else {
                        PostMessageW(h, WM_CLOSE, 0, 0);
                    }
                }
                VK_RETURN if msg.hwnd == form.controls.input || msg.hwnd == form.controls.list => {
                    form.submit()
                }
                VK_UP | VK_DOWN | VK_NEXT | VK_PRIOR
                    if msg.hwnd == form.controls.input && !form.controls.list.is_null() =>
                {
                    form.session.interact();
                    form.navigate(msg.wParam as u16);
                }
                _ => return false,
            }
        }
        true
    }
}
fn close(slot: &mut Option<Form>) {
    let Some(view) = slot.take() else {
        return;
    };
    let tool = view.session.tool();
    let window = view.session.id;
    drop(view);
    send(Signal::Closed { tool, window });
}

unsafe extern "system" fn procedure(h: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    // Reentrant notifications from our own layout and SetWindowText calls
    // must not turn into actions. Nothing in an app message is dereferenced.
    match msg {
        WM_MEASUREITEM | WM_DRAWITEM if controls::list_message(h, msg, w, l) => return 1,
        WM_SIZE | WM_DPICHANGED => {
            if msg == WM_DPICHANGED && !h.is_null() && l != 0 {
                let rect = *(l as *const windows_sys::Win32::Foundation::RECT);
                SetWindowPos(
                    h,
                    null_mut(),
                    rect.left,
                    rect.top,
                    rect.right - rect.left,
                    rect.bottom - rect.top,
                    SWP_NOZORDER | SWP_NOACTIVATE,
                );
            }
            PostMessageW(h, REFLOW, 0, 0);
        }
        WM_GETMINMAXINFO if l != 0 => {
            let min = &mut (*(l as *mut MINMAXINFO)).ptMinTrackSize;
            let dpi = GetDpiForWindow(h).max(96) as i32;
            min.x = 560 * dpi / 96;
            min.y = 390 * dpi / 96;
        }
        // Deactivation can be reentrant when presenting the other tool.
        // Defer it through this window rather than borrowing the registry twice.
        WM_ACTIVATE if w & 0xffff == WA_INACTIVE as usize => {
            PostMessageW(h, MASK, 0, 0);
        }
        WM_CLOSE | WM_TIMER | WM_COMMAND | WM_SETFOCUS | COMMAND | REFLOW | MASK
            if DESKTOP.with(|c| {
                c.try_borrow_mut()
                    .is_ok_and(|mut d| d.message(h, msg, w, l))
            }) =>
        {
            return 0
        }
        _ => {}
    }
    DefWindowProcW(h, msg, w, l)
}

pub fn run() {
    let (tx, rx) = sync_channel(24);
    DESKTOP.with(|s| s.borrow_mut().inbox = Some(rx));
    // SAFETY: class, hidden dispatcher and both windows live exclusively on
    // this message-loop thread. The reader only posts a scalar wakeup.
    unsafe {
        SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        let module = GetModuleHandleW(std::ptr::null());
        let class = WNDCLASSW {
            hInstance: module,
            lpszClassName: CLASS,
            lpfnWndProc: Some(procedure),
            hCursor: LoadCursorW(null_mut(), IDC_ARROW),
            hbrBackground: (COLOR_WINDOW + 1) as usize as _,
            ..Default::default()
        };
        if RegisterClassW(&class) == 0 {
            return;
        }
        let dispatcher = CreateWindowExW(
            0,
            CLASS,
            w!(""),
            0,
            0,
            0,
            0,
            0,
            HWND_MESSAGE,
            null_mut(),
            module,
            std::ptr::null(),
        );
        if dispatcher.is_null() {
            return;
        }
        let wake = dispatcher as usize;
        DESKTOP.with(|d| d.borrow_mut().dispatcher = wake);
        crate::reader(move |cmd| {
            tx.try_send(cmd).is_ok() && PostMessageW(wake as _, COMMAND, 0, 0) != 0
        });
        send(Signal::Ready { version: VERSION });
        let mut msg = MSG::default();
        while GetMessageW(&mut msg, null_mut(), 0, 0) > 0 {
            if DESKTOP.with(|d| d.borrow_mut().key(&msg)) {
                continue;
            }
            if msg.message == WM_KEYDOWN
                && msg.wParam == VK_TAB as usize
                && IsDialogMessageW(GetAncestor(msg.hwnd, GA_ROOT), &msg) != 0
            {
                continue;
            }
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
        DestroyWindow(dispatcher);
    }
}
