//! Owns the top-level HWND, single-instance lock, tray, hooks and wake timer.
use super::*;
use windows_sys::Win32::{
    System::RemoteDesktop::{
        WTSRegisterSessionNotification, WTSUnRegisterSessionNotification, NOTIFY_FOR_THIS_SESSION,
    },
    UI::{Accessibility::*, Shell::*},
};

const CLASS: *const u16 = w!("Samewave.NativeIsland");
pub(super) const SHORTCUT: i32 = 0x531;
const INBOX: usize = 1;
const COLLAPSE: usize = 2;
const QUIT: usize = 3;
pub(super) const LIQUID: usize = 4;
const RENDERER: usize = 5;
pub(super) const RETURN_UNIT: usize = 6;
const BUSINESS_STATUS: usize = 9;
struct Entry {
    module: Tool,
    key: u16,
    id: i32,
    menu: usize,
    label: &'static str,
}
const ENTRIES: [Entry; 2] = [
    Entry {
        module: Tool::Ask,
        key: VK_Q,
        id: 0x532,
        menu: 7,
        label: "AI 问答",
    },
    Entry {
        module: Tool::Reports,
        key: VK_L,
        id: 0x533,
        menu: 8,
        label: "检验报告检索",
    },
];
pub(super) fn tool_command(id: usize) -> Option<Tool> {
    ENTRIES.iter().find(|e| e.menu == id).map(|e| e.module)
}
fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(Some(0)).collect()
}

#[derive(Default)]
struct Shortcuts(u8);
impl Shortcuts {
    fn register(h: HWND) -> Self {
        let mut active = 0;
        for (i, key) in [VK_SPACE, ENTRIES[0].key, ENTRIES[1].key]
            .into_iter()
            .enumerate()
        {
            let id = if i == 0 { SHORTCUT } else { ENTRIES[i - 1].id };
            // SAFETY: register each binding separately on the UI thread.
            if unsafe { RegisterHotKey(h, id, MOD_CONTROL | MOD_ALT | MOD_NOREPEAT, key.into()) }
                != 0
            {
                active |= 1 << i;
            }
        }
        Self(active)
    }
    fn enabled(&self, index: usize) -> bool {
        self.0 & (1 << index) != 0
    }
    fn label(&self, index: usize, text: &str, key: &str) -> Vec<u16> {
        let hint = if self.enabled(index) {
            format!("Ctrl+Alt+{key}")
        } else {
            format!("Ctrl+Alt+{key} 不可用")
        };
        wide(&format!("{text}\t{hint}"))
    }
}
static TARGET: AtomicIsize = AtomicIsize::new(0);

fn post(h: HWND, msg: u32) {
    if !h.is_null() {
        unsafe {
            PostMessageW(h, msg, 0, 0);
        }
    }
}

unsafe extern "system" fn foreground(
    _: HWINEVENTHOOK,
    _: u32,
    _: HWND,
    _: i32,
    _: i32,
    _: u32,
    _: u32,
) {
    post(TARGET.load(Ordering::Relaxed) as _, PLATFORM);
}

// Installed only while expanded. Do not retain coordinates or suppress input.
unsafe extern "system" fn mouse(code: i32, w: WPARAM, l: LPARAM) -> LRESULT {
    if code >= 0 && w == WM_LBUTTONUP as usize {
        let h = TARGET.load(Ordering::Relaxed) as HWND;
        if GetCapture() != h
            && GetAncestor(WindowFromPoint((*(l as *const MSLLHOOKSTRUCT)).pt), GA_ROOT) != h
        {
            post(h, OUTSIDE);
        }
    }
    CallNextHookEx(null_mut(), code, w, l)
}

struct Handle(HANDLE);

impl Drop for Handle {
    fn drop(&mut self) {
        if !self.0.is_null() {
            unsafe {
                CloseHandle(self.0);
            }
        }
    }
}

fn single_instance() -> Result<Option<Handle>, String> {
    // Keep the app identifier and mutex name of the previous desktop program.
    let lock =
        Handle(unsafe { CreateMutexW(null(), 0, w!("local.samewave.island.prototype-sim")) });
    if lock.0.is_null() {
        return Err(std::io::Error::last_os_error().to_string());
    }
    if unsafe { GetLastError() } != ERROR_ALREADY_EXISTS {
        return Ok(Some(lock));
    }
    // A second launch can race registration of the first instance's HWND.
    for _ in 0..40 {
        let h = unsafe { FindWindowW(CLASS, null()) };
        if !h.is_null() {
            let mut pid = 0;
            unsafe {
                GetWindowThreadProcessId(h, &mut pid);
                if pid != 0 {
                    AllowSetForegroundWindow(pid);
                }
            }
            post(h, OPEN);
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(25));
    }
    Ok(None)
}

pub(super) struct Window {
    pub h: HWND,
    pub taskbar_created: u32,
    icon: NOTIFYICONDATAW,
    menu: HMENU,
    foreground: HWINEVENTHOOK,
    mouse: HHOOK,
    shortcuts: Shortcuts,
    pub(super) session_watch: bool,
    status: crate::business::Status,
    _lock: Handle,
}

impl Window {
    pub fn create(hardware: bool) -> Result<Option<Self>, String> {
        let Some(lock) = single_instance()? else {
            return Ok(None);
        };
        // SAFETY: all window handles belong to this UI thread. The class and
        // callback data remain valid for the entire lifetime of the window.
        unsafe {
            let module = GetModuleHandleW(null());
            let class = WNDCLASSW {
                lpfnWndProc: Some(procedure),
                hInstance: module,
                hCursor: LoadCursorW(null_mut(), IDC_HAND),
                lpszClassName: CLASS,
                ..Default::default()
            };
            if RegisterClassW(&class) == 0 {
                return Err(std::io::Error::last_os_error().to_string());
            }
            let output = if hardware {
                WS_EX_NOREDIRECTIONBITMAP
            } else {
                WS_EX_LAYERED
            };
            let h = CreateWindowExW(
                output | WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
                CLASS,
                w!("Samewave Island"),
                WS_POPUP,
                0,
                0,
                1,
                1,
                null_mut(),
                null_mut(),
                module,
                null(),
            );
            if h.is_null() {
                let error = std::io::Error::last_os_error();
                UnregisterClassW(CLASS, module);
                return Err(error.to_string());
            }
            TARGET.store(h as isize, Ordering::Release);
            let mut tip = [0u16; 128];
            for (slot, unit) in tip.iter_mut().zip("同频 Island · 模拟原型".encode_utf16()) {
                *slot = unit;
            }
            let png = include_bytes!("../../../src-tauri/icons/32x32.png");
            let icon = NOTIFYICONDATAW {
                cbSize: size_of::<NOTIFYICONDATAW>() as _,
                hWnd: h,
                uID: 1,
                uFlags: NIF_ICON | NIF_TIP | NIF_MESSAGE,
                uCallbackMessage: TRAY,
                hIcon: CreateIconFromResourceEx(
                    png.as_ptr(),
                    png.len() as _,
                    1,
                    0x30000,
                    0,
                    0,
                    LR_DEFAULTCOLOR,
                ),
                szTip: tip,
                ..Default::default()
            };
            let this = Self {
                h,
                icon,
                menu: CreatePopupMenu(),
                taskbar_created: RegisterWindowMessageW(w!("TaskbarCreated")),
                foreground: SetWinEventHook(
                    EVENT_SYSTEM_FOREGROUND,
                    EVENT_SYSTEM_FOREGROUND,
                    null_mut(),
                    Some(foreground),
                    0,
                    0,
                    WINEVENT_OUTOFCONTEXT,
                ),
                mouse: null_mut(),
                shortcuts: Shortcuts::register(h),
                // The foreground hook remains as a fallback if terminal
                // services are not ready during login.
                session_watch: WTSRegisterSessionNotification(h, NOTIFY_FOR_THIS_SESSION) != 0,
                status: crate::business::Status::Idle,
                _lock: lock,
            };
            // A modeless menu keeps reader expiry and revocation events flowing.
            let info = MENUINFO {
                cbSize: size_of::<MENUINFO>() as _,
                fMask: MIM_STYLE,
                dwStyle: MNS_MODELESS,
                ..Default::default()
            };
            let inbox = this.shortcuts.label(0, "打开消息中心", "Space");
            if this.menu.is_null()
                || SetMenuInfo(this.menu, &info) == 0
                || AppendMenuW(this.menu, MF_STRING, INBOX, inbox.as_ptr()) == 0
                || ENTRIES.iter().any(|entry| {
                    let key = (entry.key as u8 as char).to_string();
                    let text = this
                        .shortcuts
                        .label(1 + entry.module.index(), entry.label, &key);
                    AppendMenuW(this.menu, MF_STRING, entry.menu, text.as_ptr()) == 0
                })
                || AppendMenuW(
                    this.menu,
                    MF_STRING | MF_GRAYED,
                    BUSINESS_STATUS,
                    wide(this.status.label()).as_ptr(),
                ) == 0
                || AppendMenuW(this.menu, MF_STRING, COLLAPSE, w!("收起灵动岛")) == 0
                || AppendMenuW(this.menu, MF_SEPARATOR, 0, null()) == 0
                || AppendMenuW(this.menu, MF_STRING, RETURN_UNIT, w!("悬浮单元归位")) == 0
                || AppendMenuW(this.menu, MF_STRING, LIQUID, w!("内缘高光与紧凑阴影")) == 0
                || AppendMenuW(this.menu, MF_STRING | MF_GRAYED, RENDERER, w!("渲染方式")) == 0
                || AppendMenuW(this.menu, MF_SEPARATOR, 0, null()) == 0
                || AppendMenuW(this.menu, MF_STRING, QUIT, w!("退出同频")) == 0
            {
                return Err("Cannot create tray menu".into());
            }
            this.add_icon();
            Ok(Some(this))
        }
    }

    pub fn hotkey(&self, id: usize) -> Option<Event> {
        if id == SHORTCUT as usize && self.shortcuts.enabled(0) {
            return Some(Event::Open);
        }
        ENTRIES
            .iter()
            .find(|e| e.id as usize == id && self.shortcuts.enabled(1 + e.module.index()))
            .map(|e| Event::Business(e.module))
    }

    pub fn bindings(&self) -> usize {
        self.shortcuts.0.into()
    }

    pub fn set_status(&mut self, status: crate::business::Status) {
        if status == self.status {
            return;
        }
        self.status = status;
        let text = wide(status.label());
        // SAFETY: the tray menu belongs to this thread. No activation on status changes.
        unsafe {
            ModifyMenuW(
                self.menu,
                BUSINESS_STATUS as u32,
                MF_BYCOMMAND | MF_STRING | MF_GRAYED,
                BUSINESS_STATUS,
                text.as_ptr(),
            );
        }
    }

    pub fn add_icon(&self) {
        unsafe {
            Shell_NotifyIconW(NIM_ADD, &self.icon);
        }
    }

    pub fn outside_clicks(&mut self, enabled: bool) {
        if enabled && self.mouse.is_null() {
            self.mouse =
                unsafe { SetWindowsHookExW(WH_MOUSE_LL, Some(mouse), GetModuleHandleW(null()), 0) };
        } else if !enabled && !self.mouse.is_null() {
            unsafe {
                UnhookWindowsHookEx(self.mouse);
            }
            self.mouse = null_mut();
        }
    }

    pub fn command(&self, id: usize) {
        match id {
            INBOX => post(self.h, OPEN),
            COLLAPSE => post(self.h, OUTSIDE),
            QUIT => post(self.h, WM_CLOSE),
            _ => {}
        }
    }

    pub fn tray(&self, event: u32, liquid: bool, output: &surface::Surface) {
        match event {
            WM_LBUTTONUP => post(self.h, OPEN),
            WM_RBUTTONUP => unsafe {
                let mut cursor = POINT::default();
                if GetCursorPos(&mut cursor) != 0 {
                    // Reflect the actual presenter, including a runtime
                    // hardware failure. The preference is session-local.
                    CheckMenuItem(
                        self.menu,
                        LIQUID as u32,
                        MF_BYCOMMAND | if liquid { MF_CHECKED } else { MF_UNCHECKED },
                    );
                    let label = if output.hardware() {
                        w!("GPUI · 硬件加速")
                    } else if output.fell_back() {
                        w!("CPU · 已自动回退")
                    } else {
                        w!("CPU · 软件绘制")
                    };
                    ModifyMenuW(
                        self.menu,
                        RENDERER as u32,
                        MF_BYCOMMAND | MF_STRING | MF_GRAYED,
                        RENDERER,
                        label,
                    );
                    SetForegroundWindow(self.h);
                    TrackPopupMenu(
                        self.menu,
                        TPM_RIGHTBUTTON | TPM_BOTTOMALIGN,
                        cursor.x,
                        cursor.y,
                        0,
                        self.h,
                        null(),
                    );
                }
            },
            _ => {}
        }
    }
}

impl Drop for Window {
    fn drop(&mut self) {
        self.outside_clicks(false);
        TARGET.store(0, Ordering::Release);
        unsafe {
            if !self.foreground.is_null() {
                UnhookWinEvent(self.foreground);
            }
            if self.session_watch {
                WTSUnRegisterSessionNotification(self.h);
            }
            if self.shortcuts.enabled(0) {
                UnregisterHotKey(self.h, SHORTCUT);
            }
            for e in ENTRIES {
                if self.shortcuts.enabled(1 + e.module.index()) {
                    UnregisterHotKey(self.h, e.id);
                }
            }
            Shell_NotifyIconW(NIM_DELETE, &self.icon);
            if !self.icon.hIcon.is_null() {
                DestroyIcon(self.icon.hIcon);
            }
            if !self.menu.is_null() {
                DestroyMenu(self.menu);
            }
            DestroyWindow(self.h);
            UnregisterClassW(CLASS, GetModuleHandleW(null()));
        }
    }
}

/// One-shot timer, never a repeating render loop. A message wins the race
/// without requiring a permanent worker thread or system timer changes.
pub(super) struct Timer(Handle);

impl Timer {
    pub fn new() -> Self {
        Self(Handle(unsafe {
            CreateWaitableTimerExW(
                null(),
                null(),
                CREATE_WAITABLE_TIMER_HIGH_RESOLUTION,
                TIMER_ALL_ACCESS,
            )
        }))
    }

    pub fn wait(&self, ms: f64) -> Result<(), String> {
        if ms <= 0. {
            return Ok(());
        }
        let timer = self.0 .0;
        let finite = ms.is_finite();
        let due_100ns = -((ms * 10_000.).ceil() as i64);
        let timed = finite
            && !timer.is_null()
            && unsafe { SetWaitableTimer(timer, &due_100ns, 0, None, null(), 0) } != 0;
        // Fall back to the message wait timeout on older Windows versions.
        let timeout = if timed || !finite {
            INFINITE
        } else {
            (ms.ceil() as u32).min(INFINITE - 1)
        };
        let status = unsafe {
            MsgWaitForMultipleObjectsEx(
                timed as u32,
                &timer,
                timeout,
                QS_ALLINPUT,
                MWMO_INPUTAVAILABLE,
            )
        };
        if status == WAIT_FAILED {
            return Err(std::io::Error::last_os_error().to_string());
        }
        Ok(())
    }
}
