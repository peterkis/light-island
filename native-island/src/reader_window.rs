//! The desktop owns one top-level, read-only source window. Its message
//! procedure can see only the last composited bitmap and scalar input state,
//! never a report, ticket, or independent copy of the controller.
use crate::{
    content,
    draw::{Canvas, Ink, Rect},
    state::{Action, State},
    window::Wake,
};
use std::{
    cell::{Cell, RefCell},
    ptr::{null, null_mut},
    rc::Rc,
    sync::OnceLock,
};
use tiny_skia::Pixmap;
use windows_sys::{
    core::w,
    Win32::{
        Foundation::*,
        Graphics::Gdi::*,
        System::LibraryLoader::GetModuleHandleW,
        UI::{HiDpi::*, Input::KeyboardAndMouse::*, WindowsAndMessaging::*},
    },
};

#[derive(Default)]
pub struct ReaderWindow(Option<Rc<Reader>>);

struct Reader {
    hwnd: Cell<HWND>,
    wake: Wake,
    pixels: RefCell<Option<Pixmap>>,
    dirty: Cell<bool>,
    closed: Cell<bool>,
    scroll: Cell<f64>,
    limit: Cell<f64>,
    page: Cell<f64>,
    back: Cell<Option<Rect>>,
    focus: Cell<bool>,
    hot: Cell<bool>,
    held: Cell<bool>,
}

const CLASS: *const u16 = w!("Samewave.Native.SourceReader");
const STYLE: u32 = WS_OVERLAPPEDWINDOW;

fn scale(dpi: u32) -> f64 {
    if dpi == 0 {
        1.0
    } else {
        f64::from(dpi) / 96.0
    }
}

impl ReaderWindow {
    /// Only an explicit, validated source-open action is allowed to activate
    /// this window. No notification frame calls ShowWindow or SetFocus.
    pub fn open(&mut self, wake: Wake, state: &State) -> bool {
        self.close();
        if !state.source_authorized() {
            return false;
        }
        // SAFETY: the window and all callbacks live on the island UI thread.
        let hwnd = unsafe { create() };
        if hwnd.is_null() {
            return false;
        }
        let reader = Rc::new(Reader {
            hwnd: Cell::new(hwnd),
            wake,
            pixels: RefCell::default(),
            dirty: Cell::new(true),
            closed: Cell::new(false),
            scroll: Cell::new(0.),
            limit: Cell::new(0.),
            page: Cell::new(0.),
            back: Cell::new(None),
            focus: Cell::new(false),
            hot: Cell::new(false),
            held: Cell::new(false),
        });
        self.0 = Some(reader.clone());
        // SAFETY: the Rc holds this allocation until close clears GWLP_USERDATA
        // and destroys the HWND. Reentrant callbacks get shared references only.
        unsafe {
            SetWindowLongPtrW(hwnd, GWLP_USERDATA, Rc::as_ptr(&reader) as isize);
            if GetWindowLongPtrW(hwnd, GWLP_USERDATA) != Rc::as_ptr(&reader) as isize
                || (state.source_report.is_some() && !protect(hwnd))
            {
                self.close();
                return false;
            }
        }
        self.sync(state);
        if reader.closed.get() {
            self.close();
            return false;
        }
        // A hidden launcher can override the first ShowWindow of an
        // overlapped window. Show the protected reader explicitly and only
        // hand it focus once it is visible.
        unsafe {
            if SetWindowPos(
                hwnd,
                null_mut(),
                0,
                0,
                0,
                0,
                SWP_SHOWWINDOW | SWP_NOACTIVATE | SWP_NOSIZE | SWP_NOMOVE | SWP_NOZORDER,
            ) == 0
                || IsWindowVisible(hwnd) == 0
            {
                self.close();
                return false;
            }
            SetForegroundWindow(hwnd);
            SetFocus(hwnd);
        }
        true
    }

    pub fn sync(&mut self, state: &State) {
        let Some(reader) = &self.0 else {
            return;
        };
        if !state.source_authorized() {
            self.close();
            return;
        }
        let h = reader.hwnd.get();
        if h.is_null() || reader.closed.get() || !reader.dirty.replace(false) {
            return;
        }
        // Source snapshots are immutable for this HWND. Replacements always
        // come through open(), and revocation closes before another paint.
        if !reader.render(state) {
            reader.dismiss();
        }
    }

    pub fn take_closed(&mut self) -> bool {
        if self.0.as_ref().is_some_and(|r| r.closed.get()) {
            self.close();
            true
        } else {
            false
        }
    }

    pub fn close(&mut self) {
        if let Some(reader) = self.0.take() {
            let h = reader.hwnd.replace(null_mut());
            reader.clear();
            if !h.is_null() {
                // SAFETY: the sole owner detaches the callback before dropping
                // its Rc. Destroying the reader never exits the island pump.
                unsafe {
                    SetWindowLongPtrW(h, GWLP_USERDATA, 0);
                    ShowWindow(h, SW_HIDE);
                    DestroyWindow(h);
                }
            }
        }
    }
}
impl Drop for ReaderWindow {
    fn drop(&mut self) {
        self.close();
    }
}

unsafe fn protect(h: HWND) -> bool {
    let set = SetWindowDisplayAffinity(h, WDA_EXCLUDEFROMCAPTURE) != 0
        || SetWindowDisplayAffinity(h, WDA_MONITOR) != 0;
    let mut actual = 0;
    set && GetWindowDisplayAffinity(h, &mut actual) != 0 && actual != WDA_NONE
}

unsafe fn create() -> HWND {
    static REGISTERED: OnceLock<bool> = OnceLock::new();
    let instance = GetModuleHandleW(null());
    if !*REGISTERED.get_or_init(|| {
        let class = WNDCLASSW {
            lpfnWndProc: Some(procedure),
            hInstance: instance,
            lpszClassName: CLASS,
            hCursor: LoadCursorW(null_mut(), IDC_ARROW),
            ..Default::default()
        };
        RegisterClassW(&class) != 0
    }) {
        return null_mut();
    }
    let dpi = GetDpiForSystem();
    let z = scale(dpi);
    let mut work = RECT::default();
    if SystemParametersInfoW(SPI_GETWORKAREA, 0, (&mut work as *mut RECT).cast(), 0) == 0 {
        return null_mut();
    }
    let mut rect = RECT {
        right: (760. * z).round() as i32,
        bottom: (700. * z).round() as i32,
        ..Default::default()
    };
    AdjustWindowRectExForDpi(&mut rect, STYLE, 0, 0, dpi);
    let width = (rect.right - rect.left).min(work.right - work.left);
    let height = (rect.bottom - rect.top).min(work.bottom - work.top);
    let x = work.left + (work.right - work.left - width) / 2;
    let y = work.top + (work.bottom - work.top - height) / 2;
    CreateWindowExW(
        0,
        CLASS,
        w!("模拟来源边界 · 不连接真实临床系统"),
        STYLE,
        x,
        y,
        width,
        height,
        null_mut(),
        null_mut(),
        instance,
        null(),
    )
}

impl Reader {
    fn clear(&self) {
        self.back.set(None);
        if let Some(mut pixels) = self.pixels.borrow_mut().take() {
            pixels.data_mut().fill(0);
        }
    }
    fn dismiss(&self) {
        if !self.closed.replace(true) {
            self.clear();
            let h = self.hwnd.get();
            if !h.is_null() {
                unsafe {
                    ShowWindow(h, SW_HIDE);
                }
            }
            self.wake.wake();
        }
    }
    fn change(&self) {
        if !self.dirty.replace(true) {
            self.wake.wake();
        }
    }
    fn scroll_to(&self, value: f64) {
        let next = value.clamp(0., self.limit.get());
        if self.scroll.replace(next) != next {
            self.change();
        }
    }
    fn over_back(&self, l: LPARAM) -> bool {
        let z = scale(unsafe { GetDpiForWindow(self.hwnd.get()) });
        self.back
            .get()
            .is_some_and(|r| r.contains(l as i16 as f64 / z, (l >> 16) as i16 as f64 / z))
    }
    fn render(&self, state: &State) -> bool {
        let h = self.hwnd.get();
        let mut client = RECT::default();
        if unsafe { GetClientRect(h, &mut client) } == 0 {
            return false;
        }
        let (w, hgt) = (client.right, client.bottom);
        if w <= 0 || hgt <= 0 {
            return true;
        }
        if i64::from(w) * i64::from(hgt) > 32_000_000 {
            return false;
        }
        let z = scale(unsafe { GetDpiForWindow(h) });
        let (width, height) = (f64::from(w) / z, f64::from(hgt) / z);
        self.page.set((height - 80.).max(48.));
        // A resize may shorten the document, so reflow once with the clamped offset.
        for _ in 0..2 {
            let Some(pixmap) = Pixmap::new(w as u32, hgt as u32) else {
                return false;
            };
            let ink = Ink {
                scroll: self.scroll.get(),
                focus: self.focus.get().then_some(Action::CloseSource),
                hover: self.hot.get().then_some(Action::CloseSource),
                pressed: self.held.get().then_some(Action::CloseSource),
                ..Default::default()
            };
            let mut canvas = Canvas::new(pixmap, z, ink, Default::default());
            let limit = content::source(&mut canvas, state, width, height).max(0.);
            self.limit.set(limit);
            if self.scroll.get() > limit {
                self.scroll.set(limit);
                continue;
            }
            self.back.set(
                canvas
                    .hits
                    .iter()
                    .find(|(_, a)| *a == Action::CloseSource)
                    .map(|(r, _)| *r),
            );
            for pixel in canvas.pixmap.data_mut().as_chunks_mut::<4>().0 {
                pixel.swap(0, 2);
            }
            self.pixels.replace(Some(canvas.pixmap));
            unsafe {
                InvalidateRect(h, null(), 0);
            }
            return true;
        }
        false
    }
    unsafe fn paint(&self, h: HWND) {
        let mut ps = PAINTSTRUCT::default();
        let dc = BeginPaint(h, &mut ps);
        if !dc.is_null() {
            if let Some(p) = self.pixels.borrow().as_ref() {
                let (w, height) = (p.width() as i32, p.height() as i32);
                let info = BITMAPINFO {
                    bmiHeader: BITMAPINFOHEADER {
                        biSize: size_of::<BITMAPINFOHEADER>() as u32,
                        biWidth: w,
                        biHeight: -height,
                        biPlanes: 1,
                        biBitCount: 32,
                        biCompression: BI_RGB,
                        ..Default::default()
                    },
                    ..Default::default()
                };
                SetDIBitsToDevice(
                    dc,
                    0,
                    0,
                    p.width(),
                    p.height(),
                    0,
                    0,
                    0,
                    p.height(),
                    p.data().as_ptr().cast(),
                    &info,
                    DIB_RGB_COLORS,
                );
            } else {
                FillRect(dc, &ps.rcPaint, GetSysColorBrush(COLOR_WINDOW));
                let mut area = RECT::default();
                GetClientRect(h, &mut area);
                SetBkMode(dc, TRANSPARENT as i32);
                SetTextColor(dc, GetSysColor(COLOR_GRAYTEXT));
                DrawTextW(
                    dc,
                    w!("模拟来源 · 暂停显示"),
                    -1,
                    &mut area,
                    DT_CENTER | DT_VCENTER | DT_SINGLELINE,
                );
            }
        }
        EndPaint(h, &ps);
    }
}

// SAFETY: GWLP_USERDATA is installed only on the UI thread by open() and
// removed by close() or WM_NCDESTROY. No mutable State borrow crosses Win32.
unsafe extern "system" fn procedure(h: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    let ptr = GetWindowLongPtrW(h, GWLP_USERDATA) as *const Reader;
    let Some(reader) = ptr.as_ref() else {
        return DefWindowProcW(h, msg, w, l);
    };
    match msg {
        WM_ERASEBKGND => return 1,
        WM_PAINT => reader.paint(h),
        WM_CLOSE => reader.dismiss(),
        WM_NCDESTROY => {
            SetWindowLongPtrW(h, GWLP_USERDATA, 0);
            reader.hwnd.set(null_mut());
            reader.dismiss();
            return DefWindowProcW(h, msg, w, l);
        }
        WM_GETMINMAXINFO => {
            if let Some(bounds) = (l as *mut MINMAXINFO).as_mut() {
                let z = scale(GetDpiForWindow(h));
                bounds.ptMinTrackSize = POINT {
                    x: (500. * z) as i32,
                    y: (400. * z) as i32,
                };
            }
        }
        WM_DPICHANGED => {
            if let Some(r) = (l as *const RECT).as_ref() {
                SetWindowPos(
                    h,
                    null_mut(),
                    r.left,
                    r.top,
                    r.right - r.left,
                    r.bottom - r.top,
                    SWP_NOZORDER | SWP_NOACTIVATE,
                );
            }
            reader.change();
        }
        WM_SIZE => reader.change(),
        // The system's modal move/size and menu loops cannot dispatch our
        // transport queue. Do not keep presenting a revision that could have
        // been revoked while those loops are active. On return the host drains
        // queued updates before sync is allowed to draw the source again.
        WM_ENTERSIZEMOVE | WM_ENTERMENULOOP => {
            reader.clear();
            InvalidateRect(h, null(), 0);
            UpdateWindow(h);
            return DefWindowProcW(h, msg, w, l);
        }
        WM_EXITSIZEMOVE | WM_EXITMENULOOP => {
            reader.change();
            return DefWindowProcW(h, msg, w, l);
        }
        WM_MOUSEWHEEL => reader.scroll_to(reader.scroll.get() - ((w >> 16) as i16 as f64) * 0.4),
        WM_MOUSEMOVE => {
            let hot = reader.over_back(l);
            if reader.hot.replace(hot) != hot {
                reader.change();
            }
            if hot {
                SetCursor(LoadCursorW(null_mut(), IDC_HAND));
                let mut t = TRACKMOUSEEVENT {
                    cbSize: size_of::<TRACKMOUSEEVENT>() as u32,
                    dwFlags: TME_LEAVE,
                    hwndTrack: h,
                    dwHoverTime: 0,
                };
                TrackMouseEvent(&mut t);
            }
        }
        0x02a3 => {
            if reader.hot.replace(false) {
                reader.change();
            }
        }
        WM_LBUTTONDOWN => {
            reader.focus.set(false);
            if reader.over_back(l) {
                reader.held.set(true);
                SetCapture(h);
            }
            reader.change();
        }
        WM_CAPTURECHANGED | WM_CANCELMODE => {
            if reader.held.replace(false) {
                reader.change();
            }
        }
        WM_LBUTTONUP => {
            if reader.held.replace(false) {
                if GetCapture() == h {
                    ReleaseCapture();
                }
                if reader.over_back(l) {
                    reader.dismiss();
                } else {
                    reader.change();
                }
            }
        }
        WM_KEYDOWN => match w as u16 {
            VK_ESCAPE | VK_BACK => reader.dismiss(),
            VK_RETURN | VK_SPACE if reader.focus.get() => reader.dismiss(),
            VK_TAB => {
                reader.focus.set(!reader.focus.get());
                reader.scroll_to(0.);
                reader.change();
            }
            VK_HOME => reader.scroll_to(0.),
            VK_END => reader.scroll_to(reader.limit.get()),
            VK_UP => reader.scroll_to(reader.scroll.get() - 40.),
            VK_DOWN => reader.scroll_to(reader.scroll.get() + 40.),
            VK_PRIOR => reader.scroll_to(reader.scroll.get() - reader.page.get()),
            VK_NEXT | VK_SPACE => reader.scroll_to(reader.scroll.get() + reader.page.get()),
            _ => return DefWindowProcW(h, msg, w, l),
        },
        _ => return DefWindowProcW(h, msg, w, l),
    }
    0
}
