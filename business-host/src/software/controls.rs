use super::*;
use crate::{
    assistant::Phase,
    model::Page,
    native::wide,
    reports::{Filter, Search, Source},
};
use std::ptr::null;
use windows_sys::Win32::{
    Foundation::RECT,
    Graphics::Gdi::*,
    UI::Controls::{EM_EMPTYUNDOBUFFER, EM_SETCUEBANNER, EM_SETLIMITTEXT},
};
const TITLE: i32 = 1;
const QUERY: i32 = 2;
const ACTION: i32 = 3;
const CLEAR: i32 = 4;
const FIRST: i32 = 5;
const LIST: i32 = 8;
const OUT: i32 = 9;
const FOOTER: i32 = 10;

pub(super) struct Form {
    pub(super) session: Session,
    pub(super) controls: Controls,
    displayed: Option<ReadContent>,
    filter: Option<Filter>,
}

// Describes the control contents without retaining any data from a report.
#[derive(Clone, Copy, PartialEq, Eq)]
enum ReadContent {
    Hint(&'static str),
    Detail { generation: u64, ticket: u64 },
}

// Created empty and moved into a Form at most once. Never put used
// controls back in the ready list: an EDIT may retain an undo buffer.
pub(super) struct Controls {
    pub(super) hwnd: HWND,
    pub(super) input: HWND,
    pub(super) list: HWND,
    font: HFONT,
    dpi: i32,
}

fn text(h: HWND, id: i32, value: &str) {
    // SAFETY: synchronous, and the encoded buffer lives through this call.
    unsafe {
        SetDlgItemTextW(h, id, wide(value).as_ptr());
    }
}
fn control(h: HWND, id: i32, class: &str, label: &str, style: u32) -> HWND {
    // SAFETY: parent and children are owned by the current UI thread.
    unsafe {
        let c = CreateWindowExW(
            0,
            wide(class).as_ptr(),
            wide(label).as_ptr(),
            WS_CHILD | WS_VISIBLE | style,
            0,
            0,
            0,
            0,
            h,
            id as usize as _,
            GetModuleHandleW(null()),
            null(),
        );
        if c.is_null() {
            std::process::exit(4)
        }
        c
    }
}
impl Drop for Controls {
    fn drop(&mut self) {
        // SAFETY: this form uniquely owns the top-level window (all child
        // controls and timers) and the font selected into the children.
        unsafe {
            if GetDlgItem(self.hwnd, QUERY) == self.input {
                DestroyWindow(self.hwnd);
            }
            if !self.font.is_null() {
                DeleteObject(self.font);
            }
        }
    }
}
impl Controls {
    pub(super) fn usable(&self) -> bool {
        // A settings/display change or window-manager close can invalidate
        // a hidden shell. Never bind a session to a recycled or visible HWND.
        unsafe {
            let mut area = RECT::default();
            let mut rect = RECT::default();
            GetDlgItem(self.hwnd, QUERY) == self.input
                && IsWindowVisible(self.hwnd) == 0
                && GetDpiForWindow(self.hwnd) as i32 == self.dpi
                && GetWindowRect(self.hwnd, &mut rect) != 0
                && SystemParametersInfoW(SPI_GETWORKAREA, 0, (&raw mut area).cast(), 0) != 0
                && rect.left >= area.left
                && rect.right <= area.right
                && rect.top >= area.top
                && rect.bottom <= area.bottom
        }
    }
    pub(super) fn empty(tool: Tool) -> Self {
        // SAFETY: creates one initially hidden window on the owning thread.
        unsafe {
            let mut area = RECT::default();
            SystemParametersInfoW(SPI_GETWORKAREA, 0, (&raw mut area).cast(), 0);
            let scale = GetDpiForSystem() as i32;
            let width = (if tool == Tool::Ask { 684 } else { 900 } * scale / 96)
                .min(area.right - area.left);
            let height = (558 * scale / 96).min(area.bottom - area.top);
            let h = CreateWindowExW(
                0,
                CLASS,
                w!(""),
                WS_OVERLAPPEDWINDOW,
                (area.left + area.right - width) / 2,
                (area.top + area.bottom - height) / 2,
                width,
                height,
                null_mut(),
                null_mut(),
                GetModuleHandleW(null()),
                null(),
            );
            if h.is_null() {
                std::process::exit(4)
            }
            control(h, TITLE, "STATIC", "", 0);
            let input = control(
                h,
                QUERY,
                "EDIT",
                "",
                WS_TABSTOP | WS_BORDER | ES_AUTOHSCROLL as u32,
            );
            let hint = if tool == Tool::Ask {
                "输入关于灵动岛的问题"
            } else {
                crate::reports::SEARCH_HINT
            };
            SendMessageW(input, EM_SETCUEBANNER, 1, wide(hint).as_ptr() as isize);
            control(
                h,
                ACTION,
                "BUTTON",
                if tool == Tool::Ask {
                    "提问"
                } else {
                    "查看"
                },
                WS_TABSTOP,
            );
            control(
                h,
                CLEAR,
                "BUTTON",
                if tool == Tool::Ask {
                    "清空"
                } else {
                    "重置"
                },
                WS_TABSTOP,
            );
            let list = if tool == Tool::Reports {
                for (i, f) in Filter::ALL.into_iter().enumerate() {
                    control(
                        h,
                        FIRST + i as i32,
                        "BUTTON",
                        f.title(),
                        WS_TABSTOP | (BS_AUTORADIOBUTTON | BS_PUSHLIKE) as u32,
                    );
                }
                control(
                    h,
                    LIST,
                    "LISTBOX",
                    "",
                    WS_TABSTOP
                        | WS_BORDER
                        | WS_VSCROLL
                        | (LBS_NOTIFY | LBS_NOINTEGRALHEIGHT | LBS_NODATA | LBS_OWNERDRAWFIXED)
                            as u32,
                )
            } else {
                null_mut()
            };
            if tool == Tool::Reports {
                control(
                    h,
                    OUT,
                    "LISTBOX",
                    "",
                    WS_BORDER | WS_VSCROLL | WS_HSCROLL | (LBS_NOSEL | LBS_NOINTEGRALHEIGHT) as u32,
                );
            } else {
                control(
                    h,
                    OUT,
                    "EDIT",
                    "",
                    WS_BORDER | WS_VSCROLL | (ES_MULTILINE | ES_READONLY | ES_AUTOVSCROLL) as u32,
                );
            }
            control(h, FOOTER, "STATIC", "", 0);
            let mut form = Self {
                hwnd: h,
                input,
                list,
                font: null_mut(),
                dpi: 0,
            };
            form.layout();
            form
        }
    }
    pub(super) fn layout(&mut self) {
        // SAFETY: positions only existing controls, replaces the old font
        // after every child is using the new one.
        unsafe {
            let h = self.hwnd;
            let dpi = GetDpiForWindow(h).max(96) as i32;
            let unit = |n: i32| n * dpi / 96;
            let mut rect = RECT::default();
            GetClientRect(h, &mut rect);
            let (w, height) = (rect.right, rect.bottom);
            let pad = unit(17);
            let arrange = |id, x: i32, y: i32, width: i32, ht: i32| {
                MoveWindow(GetDlgItem(h, id), x, y, width.max(1), ht.max(1), 1);
            };
            arrange(TITLE, pad, pad, w - 2 * pad, unit(25));
            arrange(QUERY, pad, unit(52), w - 2 * pad - unit(182), unit(31));
            arrange(ACTION, w - pad - unit(174), unit(51), unit(82), unit(33));
            arrange(CLEAR, w - pad - unit(82), unit(51), unit(82), unit(33));
            let top = unit(99);
            let bottom = height - unit(46);
            let left = if self.list.is_null() {
                pad
            } else {
                let split = (w * 4 / 10).max(unit(231));
                for i in 0..3 {
                    arrange(
                        FIRST + i,
                        pad + i * (split - pad) / 3,
                        top,
                        (split - pad) / 3 - unit(3),
                        unit(31),
                    );
                }
                arrange(
                    LIST,
                    pad,
                    top + unit(40),
                    split - pad,
                    bottom - top - unit(40),
                );
                split + unit(12)
            };
            arrange(OUT, left, top, w - left - pad, bottom - top);
            arrange(FOOTER, pad, height - unit(34), w - 2 * pad, unit(25));
            if self.dpi != dpi {
                self.dpi = dpi;
                let font = CreateFontW(
                    -unit(15),
                    0,
                    0,
                    0,
                    FW_NORMAL as i32,
                    0,
                    0,
                    0,
                    DEFAULT_CHARSET as u32,
                    0,
                    0,
                    CLEARTYPE_QUALITY as u32,
                    0,
                    w!("Microsoft YaHei UI"),
                );
                for id in TITLE..=FOOTER {
                    let item = GetDlgItem(h, id);
                    if !item.is_null() {
                        SendMessageW(item, WM_SETFONT, font as usize, 1);
                    }
                }
                if !self.list.is_null() {
                    SendMessageW(self.list, LB_SETITEMHEIGHT, 0, unit(31) as isize);
                }
                if !self.font.is_null() {
                    DeleteObject(self.font);
                }
                self.font = font;
            }
        }
    }
}

impl Form {
    pub(super) fn open(session: Session, controls: Controls) -> Self {
        // SAFETY: never reuse a previously presented editor or output control.
        unsafe {
            SetWindowTextW(controls.hwnd, wide(native::title(session.tool())).as_ptr());
            SendMessageW(controls.input, EM_SETLIMITTEXT, session.input_limit(), 0);
        }
        Self {
            session,
            controls,
            displayed: None,
            filter: None,
        }
    }
    pub(super) fn focus(&self) {
        // SAFETY: this is the user's selected control on our thread.
        unsafe {
            SetFocus(self.controls.input);
        }
    }
    fn value(&self) -> String {
        let mut text = [0u16; 1025];
        // SAFETY: the array holds the indicated number of UTF-16 units.
        let n =
            unsafe { GetWindowTextW(self.controls.input, text.as_mut_ptr(), text.len() as i32) };
        String::from_utf16_lossy(&text[..n as usize])
    }
    fn clear_input(&self) {
        text(self.controls.hwnd, QUERY, "");
        // SAFETY: remove the editor undo buffer on scope changes.
        unsafe {
            SendMessageW(self.controls.input, EM_EMPTYUNDOBUFFER, 0, 0);
        }
    }
    pub(super) fn submit(&mut self) {
        let q = self.value();
        if self.session.submit(&q) {
            self.clear_input();
        }
        self.focus();
        self.render(false);
    }
    pub(super) fn navigate(&mut self, key: u16) {
        let Page::Reports(r) = &self.session.page else {
            return;
        };
        if r.visible.is_empty() {
            return;
        }
        let delta = if matches!(key, VK_NEXT | VK_PRIOR) {
            7
        } else {
            1
        };
        self.session.cursor = if matches!(key, VK_UP | VK_PRIOR) {
            self.session.cursor.saturating_sub(delta)
        } else {
            (self.session.cursor + delta).min(r.visible.len() - 1)
        };
        // SAFETY: index checked against the current list.
        unsafe {
            SendMessageW(self.controls.list, LB_SETCURSEL, self.session.cursor, 0);
        }
    }
    pub(super) fn changed(&mut self, id: i32, event: u32, control: HWND) {
        // SAFETY: only handle messages for this form's child controls.
        if control.is_null() || unsafe { GetDlgItem(self.controls.hwnd, id) != control } {
            return;
        }
        match (id, event) {
            (QUERY, EN_CHANGE) => {
                if !self.controls.list.is_null() {
                    self.session.query(&self.value(), None);
                    self.render(true);
                } else {
                    self.diagnose();
                }
            }
            (LIST, LBN_SELCHANGE | LBN_DBLCLK) => {
                let index = unsafe { SendMessageW(self.controls.list, LB_GETCURSEL, 0, 0) };
                if index >= 0 {
                    self.session.select(index as usize);
                    self.render(false);
                }
            }
            (CLEAR, 0) => {
                self.session.clear();
                self.clear_input();
                self.focus();
                self.render(true);
            }
            (ACTION, 0) => {
                if let Page::Reports(s) = &mut self.session.page {
                    if s.masked && s.report.is_some() {
                        s.reveal(crate::now());
                        self.focus();
                        self.render(false);
                        return;
                    }
                }
                if (matches!(&self.session.page,Page::Ask(c) if c.phase==Phase::Streaming)
                    || matches!(&self.session.page,Page::Reports(r) if r.report.is_some()||r.loading))
                    && self.session.cancel()
                {
                    self.focus();
                    self.render(false);
                } else {
                    self.submit();
                }
            }
            (_, 0) if (FIRST..FIRST + 3).contains(&id) => {
                self.session
                    .query(&self.value(), Some(Filter::ALL[(id - FIRST) as usize]));
                self.focus();
                self.render(true);
            }
            _ => {}
        }
    }
    pub(super) fn receive(&mut self, message: Command) {
        let first = matches!(&self.session.page,Page::Reports(r) if r.source==Source::Waiting);
        let changed = self
            .session
            .accept(message, || native::secure(self.controls.hwnd));
        if changed {
            if first {
                self.session.query(&self.value(), None);
            } else {
                self.clear_input();
            }
        }
        self.render(changed);
    }
    pub(super) fn diagnose(&self) {
        if crate::qa() {
            native::diagnose(
                self.controls.hwnd,
                &self.session,
                Backend::Software,
                self.value().chars().count(),
                unsafe { GetFocus() == self.controls.input },
            );
        }
    }
    pub(super) fn render(&mut self, rebuild: bool) {
        let h = self.controls.hwnd;
        match &mut self.session.page {
            Page::Ask(c) => {
                text(
                    h,
                    TITLE,
                    "AI 问答    /    本地检索演示    ·    CPU 兼容模式",
                );
                let (action,body)=match c.phase{
                    Phase::Empty=>("提问","想了解灵动岛的哪项功能？\r\n\r\n如何拖出计时器？\r\n如何检索报告？\r\n有哪些快捷键？\r\n\r\n在内置使用说明中查找答案。未连接模型，不读取报告。".to_owned()),
                    phase=>{
                        let state=match phase{Phase::Streaming=>"正在输出",Phase::Stopped=>"已停止",_=>"检索完成"};
                        let body=format!("{}\n\n{}    {}\n\n{}",c.question,state,c.references.join(" / "),c.text);
                        (if phase==Phase::Streaming{"停止输出"}else{"提问"},body.replace('\n',"\r\n"))
                    }
                };
                text(h, ACTION, action);
                text(h, OUT, &body);
                text(
                    h,
                    FOOTER,
                    "Enter 提问    ·    Esc 停止或关闭    ·    请勿输入真实资料",
                );
            }
            Page::Reports(s) => {
                s.expire(self.session.id, crate::now());
                if unsafe { GetForegroundWindow() != h } {
                    s.mask();
                }
                text(
                    h,
                    TITLE,
                    &format!(
                        "检验报告检索    /    {}    ·    {} 份    ·    只读    ·    CPU 兼容模式",
                        s.title(),
                        s.visible.len()
                    ),
                );
                text(
                    h,
                    ACTION,
                    if s.loading {
                        "取消"
                    } else if s.masked {
                        "继续阅读"
                    } else if s.report.is_some() {
                        "结束阅读"
                    } else {
                        "查看"
                    },
                );
                if rebuild {
                    fill(self.controls.list, s, self.session.cursor);
                }
                if self.filter != Some(s.filter) {
                    for f in Filter::ALL {
                        unsafe {
                            SendDlgItemMessageW(
                                h,
                                FIRST + f as i32,
                                BM_SETCHECK,
                                (f == s.filter) as usize,
                                0,
                            );
                        }
                    }
                    self.filter = Some(s.filter);
                }
                // Avoid resetting an unchanged native list on every keystroke
                // or countdown tick. Masking/expiry always replaces the body.
                let displayed = if s.shown().is_some() {
                    ReadContent::Detail {
                        generation: s.generation,
                        ticket: s.ticket,
                    }
                } else {
                    ReadContent::Hint(hint(s))
                };
                if self.displayed != Some(displayed) {
                    match displayed {
                        ReadContent::Hint(text) => display_report(h, text),
                        ReadContent::Detail { .. } => display_report(h, &describe(s)),
                    }
                    self.displayed = Some(displayed);
                }
                let expiry = if let Some(t) = s.expires {
                    format!(
                        "{} 秒后清除详情",
                        t.saturating_sub(crate::now()).div_ceil(1000)
                    )
                } else {
                    "Enter 查看".to_owned()
                };
                text(
                    h,
                    FOOTER,
                    &format!("↑ ↓ 选择    ·    {expiry}    ·    Esc 清除详情或关闭"),
                );
            }
        }
        self.diagnose();
        // SAFETY: one per-window timer. Closing the form destroys it.
        unsafe {
            KillTimer(h, 1);
            if let Some(wait) = self.session.deadline() {
                if SetTimer(h, 1, wait.as_millis().max(1) as u32, None) == 0 {
                    std::process::exit(4);
                }
            }
        }
    }
}
fn result_label(s: &Search, index: usize) -> Option<String> {
    let card = &s.rows.get(*s.visible.get(index)?)?.card;
    let flags = if card.flags > 0 {
        format!("   {} 项标记", card.flags)
    } else {
        String::new()
    };
    Some(format!("{}   {}{flags}", card.id, card.title))
}

fn fill(list: HWND, s: &Search, cursor: usize) {
    // SAFETY: the standard no-data list owns its selection and scrollbar.
    // It receives only a count. WM_DRAWITEM resolves visible indices against
    // this session, so the OS never needs a second copy of the whole catalog.
    unsafe {
        SendMessageW(list, WM_SETREDRAW, 0, 0);
        if SendMessageW(list, LB_SETCOUNT, s.visible.len(), 0) < 0 {
            std::process::exit(4);
        }
        SendMessageW(list, LB_SETTOPINDEX, 0, 0);
        if !s.visible.is_empty() {
            SendMessageW(list, LB_SETCURSEL, cursor, 0);
        }
        SendMessageW(list, WM_SETREDRAW, 1, 0);
        InvalidateRect(list, null(), 1);
    }
}

/// Called only for the system-supplied structure of the indicated message.
pub(super) unsafe fn list_message(h: HWND, msg: u32, w: WPARAM, l: LPARAM) -> bool {
    use windows_sys::Win32::UI::Controls::{
        DRAWITEMSTRUCT, MEASUREITEMSTRUCT, ODS_FOCUS, ODS_SELECTED, ODT_LISTBOX,
    };
    if w != LIST as usize || l == 0 {
        return false;
    }
    if msg == WM_MEASUREITEM {
        let item = &mut *(l as *mut MEASUREITEMSTRUCT);
        if item.CtlType != ODT_LISTBOX {
            return false;
        }
        item.itemHeight = 31 * GetDpiForWindow(h).max(96) / 96;
        return true;
    }
    let item = &*(l as *const DRAWITEMSTRUCT);
    if item.CtlType != ODT_LISTBOX || item.hwndItem != GetDlgItem(h, LIST) || item.hDC.is_null() {
        return false;
    }
    let selected = item.itemState & ODS_SELECTED != 0;
    let (bg, fg) = if selected {
        (COLOR_HIGHLIGHT, COLOR_HIGHLIGHTTEXT)
    } else {
        (COLOR_WINDOW, COLOR_WINDOWTEXT)
    };
    FillRect(item.hDC, &item.rcItem, GetSysColorBrush(bg));
    if item.itemID == u32::MAX {
        return true;
    }
    let text = DESKTOP.with(|state| {
        let Ok(desktop) = state.try_borrow() else {
            // Selection messages may request a draw before a model update
            // returns. Never borrow reentrantly or reuse a stale line.
            InvalidateRect(item.hwndItem, &item.rcItem, 0);
            return None;
        };
        let view = desktop.windows[Tool::Reports.index()].as_ref()?;
        if view.controls.hwnd != h {
            return None;
        }
        let Page::Reports(search) = &view.session.page else {
            return None;
        };
        result_label(search, item.itemID as usize)
    });
    if let Some(label) = text {
        let saved = SaveDC(item.hDC);
        if saved == 0 {
            return true;
        }
        let mut r = item.rcItem;
        let pad = (GetDpiForWindow(h).max(96) as i32 * 6) / 96;
        r.left += pad;
        r.right -= pad;
        SelectObject(item.hDC, SendMessageW(item.hwndItem, WM_GETFONT, 0, 0) as _);
        SetTextColor(item.hDC, GetSysColor(fg));
        SetBkMode(item.hDC, TRANSPARENT as i32);
        DrawTextW(
            item.hDC,
            wide(&label).as_ptr(),
            -1,
            &mut r,
            DT_SINGLELINE | DT_NOPREFIX | DT_VCENTER | DT_END_ELLIPSIS,
        );
        if item.itemState & ODS_FOCUS != 0 {
            DrawFocusRect(item.hDC, &item.rcItem);
        }
        RestoreDC(item.hDC, saved);
    }
    true
}

fn display_report(h: HWND, body: &str) {
    // SAFETY: this list belongs to the current dialog. It copies each
    // visible detail line, has no selection and supports no clipboard edits.
    unsafe {
        let view = GetDlgItem(h, OUT);
        SendMessageW(view, WM_SETREDRAW, 0, 0);
        SendMessageW(view, LB_RESETCONTENT, 0, 0);
        let dc = GetDC(view);
        let old = SelectObject(dc, SendMessageW(view, WM_GETFONT, 0, 0) as _);
        let mut extent = 0;
        for line in body.lines() {
            let line = wide(line);
            let mut pixels = windows_sys::Win32::Foundation::SIZE::default();
            GetTextExtentPoint32W(dc, line.as_ptr(), (line.len() - 1) as i32, &mut pixels);
            extent = extent.max(pixels.cx);
            if SendMessageW(view, LB_ADDSTRING, 0, line.as_ptr() as isize) < 0 {
                std::process::exit(4)
            }
        }
        SelectObject(dc, old);
        ReleaseDC(view, dc);
        SendMessageW(view, LB_SETHORIZONTALEXTENT, (extent + 10) as usize, 0);
        SendMessageW(view, WM_SETREDRAW, 1, 0);
        InvalidateRect(view, null(), 1);
    }
}
fn hint(s: &Search) -> &'static str {
    if s.loading {
        "正在读取报告…"
    } else if s.masked {
        "报告内容已遮挡。点击“继续阅读”恢复，本次阅读时间继续计算。"
    } else if !s.notice.is_empty() {
        s.notice
    } else if s.source == Source::Blocked {
        "来源不可用。连接和阅读权限恢复后可重新检索。"
    } else if s.empty_online_catalog() {
        "来源目录为空。当前没有可供检索的报告。"
    } else if s.visible.is_empty() {
        "没有匹配的报告"
    } else {
        "选择一份报告，按 Enter 查看只读详情。"
    }
}
fn describe(s: &Search) -> String {
    let Some(r) = s.shown() else {
        return hint(s).into();
    };
    let mut body = format!(
        "{}\r\n{}   ·   {}   ·   {}\r\n{}   ·   版本 {}\r\n\r\n",
        r.title, r.id, r.origin, r.sample, r.at, r.version
    );
    for finding in &r.rows {
        body.push_str(&format!(
            "{} ({})    {} {}    {}\r\n参考区间    {}\r\n\r\n",
            finding.name,
            finding.code,
            finding.value,
            finding.unit,
            finding.flag,
            finding.reference
        ));
    }
    body
}
