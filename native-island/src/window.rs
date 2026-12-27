//! Single-threaded native host. The window procedure never borrows the client:
//! Win32 is re-entrant even inside SetWindowRgn and UpdateLayeredWindow.
use std::{
    ptr::{null, null_mut},
    sync::{
        atomic::{AtomicBool, AtomicIsize, Ordering},
        Arc,
    },
    time::{Instant, SystemTime, UNIX_EPOCH},
};
use windows_sys::{
    core::w,
    Win32::{
        Foundation::*,
        System::{LibraryLoader::GetModuleHandleW, Threading::*},
        UI::{
            HiDpi::*, Input::KeyboardAndMouse::*, Shell::SHQueryUserNotificationState,
            WindowsAndMessaging::*,
        },
    },
};

#[path = "../../src-tauri/src/clinical_region.rs"]
mod clinical_region;
#[cfg(test)]
#[path = "../../scripts/rust-performance-reference.rs"]
pub(crate) mod performance_reference;
#[path = "../../src-tauri/src/platform_motion.rs"]
mod platform_motion;
#[path = "../../src-tauri/src/shadow_raster.rs"]
pub(crate) mod shadow_raster;

use crate::business_wire::Tool;
mod cadence;
mod desktop;
mod surface;
#[cfg(feature = "qa")]
pub(crate) use surface::pill_plan;

pub trait Client {
    fn event(&mut self, event: Event, env: &Env);
    fn frame(&mut self, env: &Env) -> Frame;
}

#[derive(Clone, Copy, Debug)]
pub enum Event {
    Wake,
    Move(f64, f64),
    Down(f64, f64),
    Up(f64, f64),
    Leave,
    Context(f64, f64),
    Wheel(f64),
    KeyUp(u32),
    Key(u32, bool), // virtual key, shift
    Focus(bool),
    Outside,
    Open,
    Business(Tool),
    ReturnUnit,
    Cancel,
}

#[derive(Clone, Copy, Debug, Default)]
pub struct Env {
    pub liquid: bool,
    /// Dock the second unit inside the host until the user tears it off.
    pub fusion: bool,
    /// Horizontal work area in DIPs relative to the fixed island HWND.
    pub work: Option<(f64, f64)>,
    /// Defer the outer panel filter and final composition to a hardware device.
    pub gpu: bool,
    /// Exact client size, in physical pixels. Pointer coordinates use DIPs.
    pub width: u32,
    pub height: u32,
    pub scale: f64,
    pub available: f64,
    pub available_height: f64,
    pub refresh_hz: u32,
    pub top_reserved: bool,
    /// Milliseconds since process start and Unix epoch, respectively.
    pub now: f64,
    pub wall: f64,
    pub animations: bool,
    pub notification: i32,
    pub session_hidden: bool,
    pub dark: bool,
}

impl Env {
    // Budget a wake only during a finite transition. After a delayed paint
    // the spring uses actual elapsed time rather than counting wakeups.
    pub fn frame_ms(&self) -> f64 {
        let hz = match self.refresh_hz {
            24..=480 => self.refresh_hz,
            _ => 60,
        };
        1000. / f64::from(hz)
    }
    fn tick(&mut self, start: Instant) {
        self.now = start.elapsed().as_secs_f64() * 1000.;
        self.wall = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_secs_f64()
            * 1000.;
    }
    pub fn private(&self) -> bool {
        self.session_hidden || matches!(self.notification, 1 | 4)
    }
    fn session_change(&mut self, change: u32) {
        // Do not let an unrelated focus/display change clear the lock.
        match change {
            WTS_SESSION_LOCK
            | WTS_CONSOLE_DISCONNECT
            | WTS_REMOTE_DISCONNECT
            | WTS_SESSION_LOGOFF => self.session_hidden = true,
            WTS_SESSION_UNLOCK | WTS_CONSOLE_CONNECT | WTS_REMOTE_CONNECT | WTS_SESSION_LOGON => {
                self.session_hidden = false
            }
            _ => {}
        }
    }
    fn refresh(&mut self) {
        self.animations = platform_motion::animations_enabled();
        let mut state = 0;
        if unsafe { SHQueryUserNotificationState(&mut state) } >= 0 {
            self.notification = state;
        }
    }
}

#[derive(Default)]
pub struct Frame {
    pub companion: Option<Box<Companion>>,
    pub separate: bool,
    pub pill_shadow: Option<Shadow>,
    /// None hides both the content and the independent shadow.
    /// A rendered image always starts at y=0, spans the client width,
    /// and is implicitly transparent through the remaining client rows.
    pub pixmap: Option<tiny_skia::Pixmap>,
    pub panel: Option<crate::draw::Panel>,
    pub shell: Vec<[u16; 2]>,
    pub visible_rows: Option<u32>,
    pub light: Option<crate::lighting::Light>,
    pub opacity: Option<u8>,
    pub epoch: u64,
    /// DIPs relative to the top-left of the canvas, including shift and top.
    pub polygons: Vec<Vec<[f64; 2]>>,
    pub shadow: Option<Shadow>,
    pub expanded: bool,
    /// True only at rest when reading desktop luminance is allowed.
    pub sample: bool,
    pub next_ms: Option<f64>,
    /// True only while a visual transition asks for display-rate wakes.
    pub animating: bool,
    pub business_status: crate::business::Status,
}

/// A small second target is only needed beyond the main canvas. The visual
/// owner, clock, input capture and hit coordinates remain on the main island.
pub struct Companion {
    pub origin: (i32, i32),
    pub frame: Frame,
}

impl Frame {
    /// Complete a pending frame in software without advancing the motion,
    /// authorization or reading clock a second time on device loss.
    pub(crate) fn finish_cpu(&mut self) {
        let Some(dst) = &mut self.pixmap else { return };
        let stride = dst.width() as usize * 4;
        for (row, [left, right]) in dst
            .data_mut()
            .chunks_exact_mut(stride)
            .zip(self.shell.drain(..))
        {
            for x in left..right {
                row[x as usize * 4 + 3] = 255;
            }
        }
        if let Some(light) = self.light.take() {
            light.paint(dst);
        }
        if let Some(panel) = self.panel.take() {
            panel.paint(dst, true);
        }
        if let Some(opacity) = self.opacity.take() {
            for b in dst.data_mut() {
                *b = ((u32::from(*b) * u32::from(opacity) + 127) / 255) as u8;
            }
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Shadow {
    pub settled: bool,
    pub width: f64,
    pub height: f64,
    pub radius: f64,
    pub top: f64,
    pub alpha: f64,
    pub shift: f64,
}

const NOTIFY: u32 = WM_APP + 0x1000;
const OPEN: u32 = NOTIFY + 1;
const OUTSIDE: u32 = NOTIFY + 2;
const PLATFORM: u32 = NOTIFY + 3;
const TRAY: u32 = NOTIFY + 4;
const WAKE: u32 = NOTIFY + 5;
const MOUSE_LEAVE: u32 = 0x02A3;

struct Signals {
    target: AtomicIsize,
    posted: AtomicBool,
    release_capture: AtomicBool,
    diagnostic_keys: std::sync::Mutex<std::collections::BTreeSet<Vec<u16>>>,
}

#[derive(Clone)]
pub struct Wake(Arc<Signals>);

impl Wake {
    /// Explicit QA launches can publish bounded scalar status on their own
    /// HWND. Never expose payloads, text or object identities through this API.
    pub fn diagnostic(&self, key: &str, value: usize) {
        let h = self.0.target.load(Ordering::Acquire) as HWND;
        if h.is_null()
            || !key.starts_with("Samewave.QA.")
            || key.len() > 80
            || key.contains('\0')
            || unsafe { GetWindowThreadProcessId(h, null_mut()) != GetCurrentThreadId() }
        {
            return;
        }
        let wide: Vec<u16> = key.encode_utf16().chain(Some(0)).collect();
        if let Ok(mut keys) = self.0.diagnostic_keys.lock() {
            if keys.len() >= 64 && !keys.contains(&wide) {
                return;
            }
            if unsafe { SetPropW(h, wide.as_ptr(), value as HANDLE) } != 0 {
                keys.insert(wide);
            }
        }
    }

    /// A single queued wake is enough to drain the bounded network receiver.
    pub fn wake(&self) {
        let h = self.0.target.load(Ordering::Acquire) as HWND;
        if !h.is_null() && !self.0.posted.swap(true, Ordering::AcqRel) {
            // The flag is authoritative. A saturated or nested message queue
            // may discard WAKE, but the outer pump always checks the flag.
            unsafe {
                PostMessageW(h, WAKE, 0, 0);
            }
        }
    }

    /// Acquire before the first protected paint. Release only after replacing
    /// the last protected pixels, including during revocation and disconnect.
    pub fn capture(&self, on: bool) -> bool {
        let h = self.0.target.load(Ordering::Acquire) as HWND;
        if h.is_null() || unsafe { GetWindowThreadProcessId(h, null_mut()) != GetCurrentThreadId() }
        {
            return false;
        }
        self.0.release_capture.store(!on, Ordering::Release);
        if !on {
            return true;
        }
        unsafe {
            let ok = SetWindowDisplayAffinity(h, WDA_EXCLUDEFROMCAPTURE) != 0
                || SetWindowDisplayAffinity(h, WDA_MONITOR) != 0;
            let mut actual = 0;
            let verified =
                ok && GetWindowDisplayAffinity(h, &mut actual) != 0 && actual != WDA_NONE;
            if !verified {
                self.0.release_capture.store(true, Ordering::Release);
            }
            verified
        }
    }
}

// Synchronous callbacks enqueue only scalar data, never transient Win32 pointers.
// This also covers synchronous focus, capture and DPI notifications.
unsafe extern "system" fn procedure(h: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    match msg {
        WM_ERASEBKGND => return 1,
        WM_MOUSEACTIVATE => return MA_NOACTIVATE as _,
        WM_MBUTTONUP => {
            PostMessageW(h, TRAY, 0, WM_RBUTTONUP as LPARAM);
            return 0;
        }
        WM_CLOSE => {
            PostQuitMessage(0);
            return 0;
        }
        WM_DISPLAYCHANGE | WM_DPICHANGED | WM_SETTINGCHANGE | WM_TIMECHANGE | WM_POWERBROADCAST
        | WM_SETFOCUS | WM_KILLFOCUS | WM_CANCELMODE | WM_CAPTURECHANGED | WM_HOTKEY
        | WM_COMMAND | WM_WTSSESSION_CHANGE => {
            PostMessageW(h, WM_APP + msg, w, 0);
        }
        WM_KEYDOWN | WM_KEYUP => {
            if msg == WM_KEYDOWN && matches!(w, 13 | 32) && l & (1 << 30) != 0 {
                return 0;
            }
            // Keep modifiers from this message even when key-up is already
            // queued ahead of our deferred event.
            let modifiers = isize::from(GetKeyState(VK_SHIFT as i32) < 0)
                | (isize::from(GetKeyState(VK_CONTROL as i32) < 0) << 1);
            PostMessageW(h, WM_APP + msg, w, modifiers);
            return 0;
        }
        WM_LBUTTONDOWN | WM_LBUTTONUP | WM_RBUTTONUP | WM_MOUSEMOVE | MOUSE_LEAVE
        | WM_MOUSEWHEEL | WM_MOUSEHWHEEL => {
            PostMessageW(h, WM_APP + msg, w, l);
            return 0;
        }
        _ => {}
    }
    DefWindowProcW(h, msg, w, l)
}

fn coordinates(l: LPARAM, scale: f64) -> (f64, f64) {
    (l as i16 as f64 / scale, (l >> 16) as i16 as f64 / scale)
}

#[derive(Default)]
struct Pointer {
    last: Option<LPARAM>,
    held: bool,
}

impl Pointer {
    // SAFETY: only called by the UI thread with its own live HWND.
    unsafe fn input(
        &mut self,
        h: HWND,
        msg: u32,
        w: WPARAM,
        l: LPARAM,
        scale: f64,
    ) -> Option<Event> {
        let (x, y) = coordinates(l, scale);
        match msg {
            WM_MOUSEMOVE => {
                // Region changes can produce a synthetic move at the same point.
                if self.last == Some(l) {
                    return None;
                }
                if self.last.is_none() {
                    let mut tracker = TRACKMOUSEEVENT {
                        cbSize: size_of::<TRACKMOUSEEVENT>() as _,
                        dwFlags: TME_LEAVE,
                        hwndTrack: h,
                        dwHoverTime: 0,
                    };
                    TrackMouseEvent(&mut tracker);
                }
                self.last = Some(l);
                Some(Event::Move(x, y))
            }
            MOUSE_LEAVE => {
                self.last = None;
                Some(Event::Leave)
            }
            WM_LBUTTONDOWN => {
                SetForegroundWindow(h);
                SetFocus(h);
                SetCapture(h);
                self.held = true;
                Some(Event::Down(x, y))
            }
            WM_LBUTTONUP => {
                if !self.held {
                    return None;
                }
                self.held = false;
                if GetCapture() == h {
                    ReleaseCapture();
                }
                Some(Event::Up(x, y))
            }
            WM_CAPTURECHANGED | WM_CANCELMODE => {
                if !self.held || (msg == WM_CAPTURECHANGED && GetCapture() == h) {
                    return None;
                }
                self.held = false;
                Some(Event::Cancel)
            }
            WM_RBUTTONUP => {
                SetForegroundWindow(h);
                SetFocus(h);
                Some(Event::Context(x, y))
            }
            WM_MOUSEWHEEL => Some(Event::Wheel(-((w >> 16) as i16 as f64) * 0.4)),
            WM_MOUSEHWHEEL => {
                let delta = (w >> 16) as i16;
                (delta.unsigned_abs() >= 40).then_some(Event::Key(
                    if delta > 0 { VK_RIGHT } else { VK_LEFT } as u32,
                    false,
                ))
            }
            WM_KEYDOWN if w == VK_Q as usize && l & 2 != 0 => {
                PostQuitMessage(0);
                None
            }
            WM_KEYUP => Some(Event::KeyUp(w as u32)),
            WM_KEYDOWN => Some(Event::Key(w as u32, l & 1 != 0)),
            _ => None,
        }
    }
}

struct Host {
    // Release the composition target before DestroyWindow.
    surface: surface::Surface,
    window: desktop::Window,
    env: Env,
    wake: Wake,
    pointer: Pointer,
    start: Instant,
    activate: bool,
    sampling: bool,
    sample_at: f64,
    next: f64,
    cadence: cadence::Cadence,
}

impl Host {
    fn dispatch(&mut self, msg: &MSG) -> Result<Option<Event>, String> {
        let h = self.window.h;
        let (m, w, l) = (msg.message, msg.wParam, msg.lParam);
        if msg.hwnd == h {
            match m {
                WAKE => {
                    return Ok(self
                        .wake
                        .0
                        .posted
                        .swap(false, Ordering::AcqRel)
                        .then_some(Event::Wake));
                }
                OPEN => {
                    self.activate = true;
                    return Ok(Some(Event::Open));
                }
                OUTSIDE => return Ok(Some(Event::Outside)),
                TRAY => {
                    self.window.tray(l as u32, self.env.liquid, &self.surface);
                    return Ok(None);
                }
                PLATFORM => {
                    self.env.refresh();
                    return Ok(Some(if unsafe { GetForegroundWindow() } == h {
                        Event::Wake
                    } else {
                        Event::Focus(false)
                    }));
                }
                m if m == self.window.taskbar_created => self.window.add_icon(),
                WM_APP..=NOTIFY => {
                    let event = match m - WM_APP {
                        WM_DISPLAYCHANGE | WM_DPICHANGED | WM_SETTINGCHANGE => {
                            self.env.refresh();
                            self.surface.dock(h, &mut self.env)?;
                            Some(Event::Wake)
                        }
                        WM_SETFOCUS | WM_KILLFOCUS => {
                            self.env.refresh();
                            Some(Event::Focus(m - WM_APP == WM_SETFOCUS))
                        }
                        WM_TIMECHANGE | WM_POWERBROADCAST => {
                            self.env.refresh();
                            Some(Event::Wake)
                        }
                        WM_WTSSESSION_CHANGE => {
                            self.env.session_change(w as u32);
                            self.env.refresh();
                            Some(Event::Wake)
                        }
                        WM_HOTKEY => {
                            let event = self.window.hotkey(w);
                            if matches!(event, Some(Event::Open)) {
                                self.activate = true;
                            }
                            event
                        }
                        WM_COMMAND if w == desktop::LIQUID => {
                            self.env.liquid = !self.env.liquid;
                            Some(Event::Wake)
                        }
                        WM_COMMAND if w == desktop::RETURN_UNIT => Some(Event::ReturnUnit),
                        WM_COMMAND => {
                            if let Some(tool) = desktop::tool_command(w) {
                                Some(Event::Business(tool))
                            } else {
                                self.window.command(w);
                                None
                            }
                        }
                        id => unsafe { self.pointer.input(h, id, w, l, self.env.scale) },
                    };
                    return Ok(event);
                }
                _ => {}
            }
        }
        // Preserve native messages for independent, same-thread source readers.
        unsafe {
            TranslateMessage(msg);
            DispatchMessageW(msg);
        }
        Ok(None)
    }

    fn paint(&mut self, client: &mut impl Client) -> Result<(), String> {
        let h = self.window.h;
        self.env.gpu = self.surface.hardware();
        let mut frame = client.frame(&self.env);
        let visible = frame.pixmap.is_some();
        self.window.set_status(frame.business_status);
        self.window.outside_clicks(visible && frame.expanded);
        self.surface.present(h, &self.env, &mut frame)?;
        self.surface.diagnostics(&self.wake);
        if self.wake.0.release_capture.swap(false, Ordering::AcqRel)
            && unsafe { SetWindowDisplayAffinity(h, WDA_NONE) } == 0
        {
            // Never weaken protection on failure. Retry after the next paint.
            self.wake.0.release_capture.store(true, Ordering::Release);
        }
        if std::mem::take(&mut self.activate) && visible {
            unsafe {
                SetForegroundWindow(h);
                SetFocus(h);
            }
        }
        self.next = self.cadence.schedule(
            self.env.now,
            self.env.frame_ms(),
            frame.animating,
            frame.next_ms,
        );
        self.sampling = visible && frame.sample && !matches!(self.env.notification, 1..=4 | 6);
        if !visible {
            self.pointer = Pointer::default();
            if unsafe { GetCapture() } == h {
                unsafe {
                    ReleaseCapture();
                }
            }
        }
        Ok(())
    }

    fn pump(&mut self, client: &mut impl Client) -> Result<(), String> {
        let timer = desktop::Timer::new();
        self.env.refresh();
        self.surface.dock(self.window.h, &mut self.env)?;
        let mut dirty = true;
        loop {
            let mut msg = MSG::default();
            // Bound message batches so a continuously active source cannot
            // postpone expiry or motion indefinitely.
            for _ in 0..64 {
                if unsafe { PeekMessageW(&mut msg, null_mut(), 0, 0, PM_REMOVE) } == 0 {
                    break;
                }
                if msg.message == WM_QUIT {
                    return Ok(());
                }
                if let Some(event) = self.dispatch(&msg)? {
                    self.env.tick(self.start);
                    client.event(event, &self.env);
                    dirty = true;
                }
            }
            self.env.tick(self.start);
            // A native reader resize can run its own modal dispatch loop.
            // Drain its pending network changes before painting another frame.
            if self.wake.0.posted.swap(false, Ordering::AcqRel) {
                client.event(Event::Wake, &self.env);
                dirty = true;
            }
            if dirty || self.env.now >= self.next {
                self.paint(client)?;
                dirty = false;
            }
            if self.sampling && self.env.now >= self.sample_at {
                self.sample_at = self.env.now + 2_000.;
                if let Some(dark) = self.surface.dark(&self.env) {
                    if self.env.dark != dark {
                        self.env.dark = dark;
                        dirty = true;
                        continue;
                    }
                }
            }
            let deadline = if self.sampling {
                self.next.min(self.sample_at)
            } else {
                self.next
            };
            timer.wait(deadline - self.start.elapsed().as_secs_f64() * 1000.)?;
        }
    }
}

impl Drop for Host {
    fn drop(&mut self) {
        self.wake.0.target.store(0, Ordering::Release);
        if let Ok(keys) = self.wake.0.diagnostic_keys.lock() {
            for key in keys.iter() {
                unsafe {
                    RemovePropW(self.window.h, key.as_ptr());
                }
            }
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) enum Appearance {
    #[default]
    Standard,
    Liquid,
    Classic,
}

impl Appearance {
    pub fn parse(value: &str) -> Result<Self, String> {
        match value {
            "standard" => Ok(Self::Standard),
            "liquid" => Ok(Self::Liquid),
            "classic" => Ok(Self::Classic),
            _ => Err("Expected --effects=standard, liquid or classic".into()),
        }
    }
    fn from_args(args: impl Iterator<Item = String>) -> Result<Self, String> {
        let mut flags =
            args.filter_map(|value| value.strip_prefix("--effects=").map(str::to_owned));
        let Some(flag) = flags.next() else {
            return Ok(Self::default());
        };
        if flags.next().is_some() {
            return Err("Duplicate --effects".into());
        }
        Self::parse(&flag)
    }
}

pub fn run<C: Client>(make: impl FnOnce(Wake) -> C) -> Result<(), String> {
    unsafe {
        // COM can create a hidden HWND before the graphics factories return,
        // locking the process default. The island and its reader share this thread.
        if SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2) == 0 {
            SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        }
    }
    let renderer = surface::Choice::from_args(std::env::args().skip(1))?;
    let effects = Appearance::from_args(std::env::args().skip(1))?;
    let Some(window) = desktop::Window::create(renderer != surface::Choice::Cpu)? else {
        return Ok(());
    };
    let surface = surface::Surface::new(window.h, renderer)?;
    let wake = Wake(Arc::new(Signals {
        target: AtomicIsize::new(window.h as isize),
        posted: AtomicBool::new(false),
        release_capture: AtomicBool::new(false),
        diagnostic_keys: Default::default(),
    }));
    let mut host = Host {
        window,
        wake: wake.clone(),
        surface,
        env: Env {
            liquid: effects == Appearance::Liquid,
            fusion: effects != Appearance::Classic,
            ..Default::default()
        },
        pointer: Pointer::default(),
        start: Instant::now(),
        activate: false,
        sampling: false,
        sample_at: 0.,
        next: 0.,
        cadence: cadence::Cadence::default(),
    };
    if std::env::args().any(|a| a == "--qa-native") {
        wake.diagnostic("Samewave.QA.Hotkeys", host.window.bindings());
        wake.diagnostic(
            "Samewave.QA.SessionWatch",
            host.window.session_watch as usize,
        );
    }
    let mut client = make(wake);
    host.pump(&mut client)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn explicit_windows_lock_survives_unrelated_foreground_updates() {
        let mut env = Env::default();
        env.session_change(WTS_SESSION_LOCK);
        env.notification = 5;
        assert!(env.private());
        env.session_change(WTS_SESSION_UNLOCK);
        assert!(!env.private());
        env.session_change(WTS_REMOTE_DISCONNECT);
        assert!(env.private());
        env.notification = 1;
        env.session_change(WTS_REMOTE_CONNECT);
        assert!(env.private());
    }
    #[test]
    fn the_desktop_defaults_to_dragging_with_separate_optional_lighting() {
        let parse = |options: &[&str]| Appearance::from_args(options.iter().map(|v| v.to_string()));
        assert_eq!(parse(&[]), Ok(Appearance::Standard));
        assert_eq!(
            parse(&["--renderer=cpu", "--effects=classic"]),
            Ok(Appearance::Classic)
        );
        assert_eq!(parse(&["--effects=liquid"]), Ok(Appearance::Liquid));
        assert!(parse(&["--effects=liquid", "--effects=classic"]).is_err());
        assert!(parse(&["--effects=missing"]).is_err());
    }

    #[test]
    fn frame_budget_tracks_the_current_display_and_ignores_invalid_rates() {
        for (rate, hz) in [
            (0, 60),
            (1, 60),
            (60, 60),
            (120, 120),
            (144, 144),
            (u32::MAX, 60),
        ] {
            let env = Env {
                refresh_hz: rate,
                ..Default::default()
            };
            assert_eq!(env.frame_ms(), 1000. / f64::from(hz));
        }
    }
    #[test]
    fn captured_drag_preserves_negative_coordinates_at_non_integer_dpi() {
        assert_eq!(coordinates(0xfffb_000f, 1.25), (12., -4.));
        assert_eq!(coordinates(0x0000_fffd, 1.5), (-2., 0.));
    }
}
