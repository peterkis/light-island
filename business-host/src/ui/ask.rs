use super::pane::*;
use crate::assistant::{Conversation, Phase, SUGGESTIONS};
use gpui_kit::{
    component::{
        button::{Button, ButtonVariants},
        input::Input,
        scroll::ScrollableElement,
        Disableable,
    },
    div,
    prelude::*,
    px, rgb, Context, Div, FontWeight,
};

impl Pane {
    pub(super) fn ask(&self, c: &Conversation, cx: &mut Context<Self>) -> Div {
        let running = c.phase == Phase::Streaming;
        let empty = c.phase == Phase::Empty;
        let title = row()
            .justify_between()
            .px(px(24.))
            .h(px(60.))
            .flex_shrink_0()
            .border_b_1()
            .border_color(rgb(LINE))
            .child(
                row()
                    .gap(px(10.))
                    .child(icon("sparkles", 19., TEAL))
                    .child(heading("AI 问答"))
                    .child(badge("本地检索演示")),
            )
            .child(
                Button::new("new")
                    .ghost()
                    .label("清空")
                    .disabled(empty && self.input.read(cx).value().is_empty())
                    .on_click(cx.listener(|this, _, w, cx| this.clear(w, cx))),
            );
        let main = if empty {
            col()
                .flex_1()
                .justify_center()
                .items_center()
                .gap(px(10.))
                .child(
                    row()
                        .justify_center()
                        .size(px(50.))
                        .rounded(px(16.))
                        .bg(rgb(TINT))
                        .child(icon("messages-square", 26., TEAL)),
                )
                .child(
                    heading("想了解灵动岛的哪项功能？")
                        .text_size(px(22.))
                        .line_height(px(34.)),
                )
                .child(
                    label("在内置的使用说明中查找答案。未连接模型，不读取报告。")
                        .text_size(px(13.)),
                )
                .child(
                    row()
                        .justify_center()
                        .flex_wrap()
                        .gap(px(8.))
                        .mt(px(13.))
                        .children(SUGGESTIONS.into_iter().enumerate().map(|(i, q)| {
                            Button::new(("question", i)).label(q).on_click(cx.listener(
                                move |this, _, w, cx| {
                                    this.input.update(cx, |input, cx| input.set_value(q, w, cx));
                                    this.submit(w, cx);
                                },
                            ))
                        })),
                )
        } else {
            let state = match c.phase {
                Phase::Complete => "检索完成",
                Phase::Stopped => "已停止",
                _ => "正在输出",
            };
            let author = row()
                .gap(px(8.))
                .child(icon("book-open", 17., TEAL))
                .child(heading("灵动岛使用说明").text_size(px(14.)))
                .child(label(state));
            let answer = col()
                .gap(px(12.))
                .flex_shrink_0()
                .child(author)
                .child(
                    div()
                        .pl(px(25.))
                        .line_height(px(25.))
                        .text_size(px(15.))
                        .child(c.text.clone()),
                )
                .when(!c.references.is_empty(), |v| {
                    v.child(
                        row()
                            .pl(px(25.))
                            .gap(px(8.))
                            .flex_wrap()
                            .child(label("命中条目"))
                            .children(c.references.iter().map(|&s| label(s).text_color(rgb(TEAL)))),
                    )
                });
            col().flex_1().min_h_0().overflow_hidden().child(
                col()
                    .id(("answer", c.generation as usize))
                    .size_full()
                    .gap(px(23.))
                    .p(px(24.))
                    .child(
                        row().justify_end().flex_shrink_0().pl(px(60.)).child(
                            div()
                                .rounded(px(13.))
                                .bg(rgb(TINT))
                                .text_color(rgb(0x074d46))
                                .px(px(16.))
                                .py(px(10.))
                                .child(c.question.clone()),
                        ),
                    )
                    .child(answer)
                    .overflow_y_scrollbar(),
            )
        };
        let action = if running {
            Button::new("cancel")
                .label("停止输出")
                .on_click(cx.listener(|this, _, w, cx| {
                    this.session.cancel();
                    this.arm(cx);
                    this.focus(w, cx);
                }))
        } else {
            Button::new("send")
                .primary()
                .label("提问")
                .disabled(self.input.read(cx).value().trim().is_empty())
                .on_click(cx.listener(|this, _, w, cx| this.submit(w, cx)))
        };
        let composer = col()
            .px(px(24.))
            .pt(px(14.))
            .pb(px(16.))
            .gap(px(9.))
            .flex_shrink_0()
            .child(
                row()
                    .gap(px(10.))
                    .rounded(px(15.))
                    .border_1()
                    .border_color(rgb(0xb3ccc9))
                    .bg(rgb(PAPER))
                    .p(px(9.))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .child(Input::new(&self.input).appearance(false)),
                    )
                    .child(action),
            )
            .child(
                row()
                    .justify_between()
                    .gap(px(6.))
                    .child(label("仅供原型演示，请勿输入真实资料。"))
                    .child(
                        label(if running {
                            "Esc 停止输出"
                        } else {
                            "Enter 提问    ·    Esc 关闭"
                        })
                        .font_weight(FontWeight::MEDIUM),
                    ),
            );
        col().size_full().child(title).child(main).child(composer)
    }
}
