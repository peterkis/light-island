//! Narrow HWND boundary for both renderers. No injected keystrokes.
use crate::{
    business_wire::{Backend, Tool},
    model::{Page, Session},
};
use windows_sys::Win32::{
    Foundation::HWND,
    System::Threading::GetCurrentProcessId,
    UI::{
        Input::KeyboardAndMouse::{GetFocus, SetFocus},
        WindowsAndMessaging::*,
    },
};

// Only screen geometry is used to position a newly allocated blank surface.
// A display/DPI change invalidates it instead of reopening off screen.
#[derive(Clone, Copy)]
pub struct Placement {
    bounds: windows_sys::Win32::Foundation::RECT,
    dpi: u32,
}
impl Placement {
    pub fn read(h: HWND) -> Option<Self> {
        if !owned(h) {
            return None;
        }
        let mut bounds = windows_sys::Win32::Foundation::RECT::default();
        // SAFETY: read geometry on the owning UI thread.
        unsafe {
            if GetWindowRect(h, &mut bounds) == 0 || IsIconic(h) != 0 {
                return None;
            }
            let dpi = windows_sys::Win32::UI::HiDpi::GetDpiForWindow(h);
            (dpi > 0 && bounds.right > bounds.left && bounds.bottom > bounds.top)
                .then_some(Self { bounds, dpi })
        }
    }
    pub fn position_hidden(self, h: HWND) -> bool {
        if !owned(h) {
            return false;
        }
        let b = self.bounds;
        // SAFETY: size only an invisible, unbound target. Do not show it,
        // change keyboard focus or interact with another window.
        unsafe {
            IsWindowVisible(h) == 0
                && SetWindowPos(
                    h,
                    std::ptr::null_mut(),
                    b.left,
                    b.top,
                    b.right - b.left,
                    b.bottom - b.top,
                    SWP_NOZORDER | SWP_NOACTIVATE,
                ) != 0
                && self.matches_hidden(h)
        }
    }
    pub fn matches_hidden(self, h: HWND) -> bool {
        let Some(now) = Self::read(h) else {
            return false;
        };
        let a = now.bounds;
        let b = self.bounds;
        let mut area = windows_sys::Win32::Foundation::RECT::default();
        // SAFETY: system work area is written directly to a local RECT.
        unsafe {
            IsWindowVisible(h) == 0
                && now.dpi == self.dpi
                && SystemParametersInfoW(SPI_GETWORKAREA, 0, (&raw mut area).cast(), 0) != 0
                && a.left == b.left
                && a.right == b.right
                && a.top == b.top
                && a.bottom == b.bottom
                && a.left >= area.left
                && a.top >= area.top
                && a.right <= area.right
                && a.bottom <= area.bottom
        }
    }
}

pub fn title(tool: Tool) -> &'static str {
    match tool {
        Tool::Ask => "同频 · AI 问答",
        Tool::Reports => "同频 · 检验报告检索",
    }
}
pub fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16()
        .map(|c| if c == 0 { 0xfffd } else { c })
        .chain(Some(0))
        .collect()
}
fn owned(h: HWND) -> bool {
    let mut pid = 0;
    // SAFETY: compare with our PID before touching a possibly recycled HWND.
    unsafe {
        !h.is_null() && GetWindowThreadProcessId(h, &mut pid) != 0 && pid == GetCurrentProcessId()
    }
}

pub fn activate(h: HWND, first: bool) -> bool {
    if !owned(h) {
        return false;
    }
    // SAFETY: the island grants foreground rights to this process only
    // for a user-initiated shortcut or click. Do not emulate input.
    unsafe {
        // A hidden existing HWND may have been revoked while a second
        // activation was queued. Only a new window may reveal itself.
        if !first && IsWindowVisible(h) == 0 {
            return false;
        }
        if IsIconic(h) != 0 {
            ShowWindow(h, SW_RESTORE);
        } else if IsWindowVisible(h) == 0 {
            ShowWindow(h, SW_SHOWNOACTIVATE);
        }
        if GetForegroundWindow() != h {
            SetForegroundWindow(h);
        }
        // In particular do not bounce a focused Win32 EDIT through its
        // parent on repeated activation. The caller focuses the editor.
        let focus = GetFocus();
        if focus.is_null() || GetAncestor(focus, GA_ROOT) != h {
            SetFocus(h);
        }
    }
    true
}

pub fn secure(h: HWND) -> bool {
    if !owned(h) {
        return false;
    }
    // SAFETY: this window and the calling thread belong to this process.
    unsafe {
        let mut policy = WDA_NONE;
        if SetWindowDisplayAffinity(h, WDA_EXCLUDEFROMCAPTURE) == 0
            && SetWindowDisplayAffinity(h, WDA_MONITOR) == 0
        {
            return false;
        }
        GetWindowDisplayAffinity(h, &mut policy) != 0 && policy != WDA_NONE
    }
}

pub fn property(h: HWND, key: &str, v: usize) {
    if !crate::qa() || !owned(h) {
        return;
    }
    // SAFETY: the window owns these diagnostic scalars. No text,
    // query, source identity or report content is published.
    unsafe {
        SetPropW(h, wide(&format!("Samewave.Tool.{key}")).as_ptr(), v as _);
    }
}

pub fn diagnose(h: HWND, session: &Session, backend: Backend, input: usize, focused: bool) {
    if !crate::qa() {
        return;
    }
    property(h, "Kind", session.tool().index() + 1);
    property(h, "Renderer", if backend == Backend::Gpu { 1 } else { 2 });
    property(h, "Window", session.id as usize);
    property(h, "Input", input);
    property(h, "Focus", focused as usize);
    match &session.page {
        Page::Ask(c) => {
            property(h, "Phase", c.phase as usize + 1);
            property(h, "Output", c.text.chars().count());
            property(h, "Hits", c.references.len());
        }
        Page::Reports(s) => {
            property(h, "Source", s.source as usize + 1);
            property(h, "Rows", s.visible.len());
            property(h, "Filter", s.filter as usize + 1);
            property(h, "Selection", s.selected.map_or(0, |n| n + 1));
            property(h, "Loading", s.loading as usize);
            property(h, "Masked", s.masked as usize);
            property(
                h,
                "MaskDue",
                if s.masked {
                    0
                } else {
                    s.next_tick().unwrap_or_default() as usize
                },
            );
            property(h, "Items", s.shown().map_or(0, |r| r.rows.len()));
            property(h, "Expiry", s.expires.unwrap_or_default() as usize);
            property(
                h,
                "Protected",
                (s.source == crate::reports::Source::Live) as usize,
            );
        }
    }
}
