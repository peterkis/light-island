use crate::{
    business_wire::{Backend, Command, Tool},
    model::{Page, Session},
    native,
    reports::{Filter, Source},
};
use gpui_kit::{
    component::input::{InputEvent, InputState},
    div,
    prelude::*,
    px, rgb, svg, App, Context, Div, Entity, Focusable, FontWeight, KeyDownEvent, ScrollStrategy,
    Svg, Task, UniformListScrollHandle, Window,
};

pub(super) const INK: u32 = 0x172b3c;
pub(super) const QUIET: u32 = 0x596d7b;
pub(super) const LINE: u32 = 0xe0e7eb;
pub(super) const PAPER: u32 = 0xffffff;
pub(super) const MIST: u32 = 0xf6f9fa;
pub(super) const TEAL: u32 = 0x087567;
pub(super) const TINT: u32 = 0xe5f6f0;

pub(super) fn icon(name: &'static str, n: f32, color: u32) -> Svg {
    svg()
        .path(format!("icons/{name}.svg"))
        .size(px(n))
        .text_color(rgb(color))
        .flex_shrink_0()
}
pub(super) fn row() -> Div {
    div().flex().flex_row().items_center()
}
pub(super) fn col() -> Div {
    div().flex().flex_col()
}
pub(super) fn heading(text: impl Into<gpui_kit::SharedString>) -> Div {
    div()
        .font_weight(FontWeight::SEMIBOLD)
        .text_size(px(16.))
        .text_color(rgb(INK))
        .child(text.into())
}
pub(super) fn label(text: impl Into<gpui_kit::SharedString>) -> Div {
    div()
        .text_size(px(12.))
        .text_color(rgb(QUIET))
        .child(text.into())
}
pub(super) fn badge(text: impl Into<gpui_kit::SharedString>) -> Div {
    row()
        .gap(px(5.))
        .px(px(9.))
        .py(px(4.))
        .rounded_full()
        .bg(rgb(TINT))
        .text_color(rgb(TEAL))
        .text_size(px(12.))
        .child(div().size(px(6.)).rounded_full().bg(rgb(TEAL)))
        .child(text.into())
}
pub(super) struct Pane {
    pub(super) session: Session,
    pub(super) input: Entity<InputState>,
    pub(super) scroll: UniformListScrollHandle,
    pub(super) hwnd: usize,
    task: Option<Task<()>>,
}

impl Pane {
    pub(super) fn new(session: Session, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let placeholder = match session.tool() {
            Tool::Ask => "输入关于灵动岛的问题",
            Tool::Reports => crate::reports::SEARCH_HINT,
        };
        let limit = session.input_limit();
        let input = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder(placeholder)
                .validate(move |value, _| value.chars().count() <= limit)
        });
        // GPUI's first draw installs the platform text input handler.
        // Give it the editor in that draw instead of waiting for a second frame.
        input.update(cx, |input, cx| input.focus(window, cx));
        cx.observe_window_activation(window, |this, window, cx| {
            if !window.is_window_active() {
                this.session.mask();
                cx.notify();
            }
        })
        .detach();
        cx.subscribe_in(
            &input,
            window,
            |this, _, event: &InputEvent, window, cx| match event {
                InputEvent::PressEnter { .. } if !this.input.read(cx).is_composing() => {
                    this.submit(window, cx)
                }
                InputEvent::Change if this.session.tool() == Tool::Reports => this.filter(None, cx),
                _ => cx.notify(),
            },
        )
        .detach();
        Self {
            session,
            input,
            scroll: UniformListScrollHandle::new(),
            task: None,
            hwnd: super::handle(window),
        }
    }
    pub(super) fn present(
        &mut self,
        first: bool,
        reduced: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !native::activate(self.hwnd as _, first) {
            return;
        }
        self.session.reduced = reduced;
        if !self.input.read(cx).focus_handle(cx).is_focused(window) {
            self.focus(window, cx);
        }
        self.expire();
        cx.notify();
        window.refresh();
    }
    fn expire(&mut self) {
        if let Page::Reports(r) = &mut self.session.page {
            r.expire(self.session.id, crate::now());
        }
    }
    pub(super) fn focus(&self, window: &mut Window, cx: &mut Context<Self>) {
        self.input.update(cx, |input, cx| input.focus(window, cx));
    }
    fn blank(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.input
            .update(cx, |input, cx| input.set_value("", window, cx));
    }
    pub(super) fn receive(&mut self, cmd: Command, window: &mut Window, cx: &mut Context<Self>) {
        let first = matches!(&self.session.page,Page::Reports(r) if r.source==Source::Waiting);
        if self.session.accept(cmd, || native::secure(self.hwnd as _)) {
            // Initial data can arrive after the first character. Never carry
            // a query or editor undo history across a scope change.
            if first {
                self.filter(None, cx);
            } else {
                self.blank(window, cx);
                self.scroll.scroll_to_item(0, ScrollStrategy::Top);
            }
        }
        self.arm(cx);
    }
    pub(super) fn filter(&mut self, filter: Option<Filter>, cx: &mut Context<Self>) {
        self.session.query(&self.input.read(cx).value(), filter);
        self.scroll.scroll_to_item(0, ScrollStrategy::Top);
        self.arm(cx);
    }
    pub(super) fn clear(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.blank(window, cx);
        self.session.clear();
        self.scroll.scroll_to_item(0, ScrollStrategy::Top);
        self.focus(window, cx);
        self.arm(cx);
    }
    pub(super) fn submit(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let value = self.input.read(cx).value();
        if self.session.submit(&value) {
            self.blank(window, cx);
        }
        self.focus(window, cx);
        self.arm(cx);
    }
    pub(super) fn arm(&mut self, cx: &mut Context<Self>) {
        // Cancel the previous clock when changing the selection or answer.
        // A timer owns only a weak entity, never a query or report.
        self.task = self.session.deadline().map(|mut delay| {
            cx.spawn(async move |weak, cx| loop {
                cx.background_executor().timer(delay).await;
                let Ok(Some(next)) = weak.update(cx, |pane, cx| {
                    pane.session.step();
                    cx.notify();
                    pane.session.deadline()
                }) else {
                    break;
                };
                delay = next;
            })
        });
        cx.notify();
    }
    fn key(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let key = &event.keystroke;
        if self.input.read(cx).is_composing() {
            return;
        }
        match key.key.as_str() {
            "w" if key.modifiers.control => window.remove_window(),
            "escape" => {
                if self.session.cancel() {
                    self.arm(cx);
                } else {
                    window.remove_window();
                }
            }
            "l" if key.modifiers.control => self.focus(window, cx),
            "up" | "down" | "pageup" | "pagedown" => {
                self.session.interact();
                let Page::Reports(r) = &self.session.page else {
                    return;
                };
                if r.visible.is_empty() {
                    return;
                }
                let step = if key.key.starts_with("page") { 6 } else { 1 };
                self.session.cursor = if key.key.ends_with("up") {
                    self.session.cursor.saturating_sub(step)
                } else {
                    (self.session.cursor + step).min(r.visible.len() - 1)
                };
                self.scroll
                    .scroll_to_item(self.session.cursor, ScrollStrategy::Nearest);
                cx.notify();
            }
            _ => return,
        }
        cx.stop_propagation();
    }
    fn diagnostics(&self, window: &Window, cx: &App) {
        if !crate::qa() || self.hwnd == 0 {
            return;
        }
        let input = self.input.read(cx);
        native::diagnose(
            self.hwnd as _,
            &self.session,
            Backend::Gpu,
            input.value().chars().count(),
            input.focus_handle(cx).is_focused(window),
        );
    }
}
impl Render for Pane {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.expire();
        self.diagnostics(window, cx);
        let body = match &self.session.page {
            Page::Ask(chat) => self.ask(chat, cx),
            Page::Reports(search) => self.results(search, cx),
        };
        col()
            .size_full()
            .bg(rgb(PAPER))
            .text_color(rgb(INK))
            .text_size(px(14.))
            .font_family("Microsoft YaHei UI")
            .line_height(px(21.))
            .capture_key_down(cx.listener(Self::key))
            .on_scroll(cx.listener(|this, _, _, _| this.session.interact()))
            .child(body)
    }
}
