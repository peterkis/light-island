use super::pane::*;
use crate::{
    business_wire::Finding,
    model::Page,
    native,
    reports::{Filter, Search, Source},
};
use gpui_kit::{
    component::{
        button::{Button, ButtonVariants},
        input::Input,
        scroll::{ScrollableElement, Scrollbar},
    },
    div,
    prelude::*,
    px, rgb, uniform_list, AnyElement, Context, Div, FontWeight,
};

impl Pane {
    pub(super) fn results(&self, s: &Search, cx: &mut Context<Self>) -> Div {
        let title = row()
            .justify_between()
            .px(px(22.))
            .h(px(59.))
            .border_b_1()
            .border_color(rgb(LINE))
            .flex_shrink_0()
            .child(
                row()
                    .gap(px(11.))
                    .child(icon("flask-conical", 19., TEAL))
                    .child(heading("检验报告检索"))
                    .child(badge(s.title())),
            )
            .child(label("只读   /   合成数据"));
        let controls = row()
            .gap(px(10.))
            .py(px(14.))
            .px(px(20.))
            .flex_shrink_0()
            .child(
                div().flex_1().min_w_0().child(
                    Input::new(&self.input)
                        .prefix(icon("search", 16., QUIET))
                        .cleanable(true),
                ),
            )
            .children(Filter::ALL.into_iter().enumerate().map(|(i, f)| {
                let button = Button::new(("filter", i)).label(f.title());
                (if f == s.filter {
                    button.primary()
                } else {
                    button.ghost()
                })
                .on_click(cx.listener(move |this, _, w, cx| {
                    this.filter(Some(f), cx);
                    this.focus(w, cx);
                }))
            }))
            .child(
                Button::new("clear")
                    .label("重置")
                    .on_click(cx.listener(|this, _, w, cx| this.clear(w, cx))),
            );
        let list = col()
            .w(px(302.))
            .h_full()
            .flex_shrink_0()
            .overflow_hidden()
            .border_r_1()
            .border_color(rgb(LINE))
            .child(
                row()
                    .justify_between()
                    .px(px(18.))
                    .h(px(40.))
                    .bg(rgb(MIST))
                    .border_b_1()
                    .border_color(rgb(LINE))
                    .flex_shrink_0()
                    .child(
                        label(format!("{} 份报告", s.visible.len()))
                            .font_weight(FontWeight::SEMIBOLD),
                    )
                    .child(
                        label("按报告时间排序").when(s.source != Source::Demo, |v| v.invisible()),
                    ),
            )
            .child(
                col()
                    .flex_1()
                    .min_h_0()
                    .relative()
                    .overflow_hidden()
                    .child(self.list(s, cx))
                    .when(!s.visible.is_empty(), |v| {
                        v.child(Scrollbar::vertical(&self.scroll).viewport_from_layout())
                    }),
            );
        let footer = row()
            .justify_between()
            .gap(px(8.))
            .h(px(38.))
            .px(px(20.))
            .flex_shrink_0()
            .border_t_1()
            .border_color(rgb(LINE))
            .child(label(
                "↑ ↓ 选择    ·    Enter 查看    ·    Esc 清除详情或关闭",
            ))
            .child(label("标记沿用来源，仅供原型演示"));
        col()
            .size_full()
            .child(title)
            .child(controls)
            .child(
                row()
                    .flex_1()
                    .min_h_0()
                    .overflow_hidden()
                    .border_t_1()
                    .border_color(rgb(LINE))
                    .child(list)
                    .child(self.detail(s, cx)),
            )
            .child(footer)
    }
    fn list(&self, s: &Search, cx: &Context<Self>) -> AnyElement {
        if s.visible.is_empty() {
            let msg = match s.source {
                Source::Blocked => "当前无法读取报告",
                Source::Waiting => "正在加载",
                Source::Live if s.empty_online_catalog() => "来源目录为空",
                _ => "没有匹配的报告",
            };
            return col().p(px(20.)).child(label(msg)).into_any_element();
        }
        let weak = cx.weak_entity();
        let generation = s.generation;
        uniform_list("report-list", s.visible.len(), move |range, _, cx| {
            let Some(entity) = weak.upgrade() else {
                return vec![];
            };
            let pane = entity.read(cx);
            let Page::Reports(data) = &pane.session.page else {
                return vec![];
            };
            if data.generation != generation {
                return vec![];
            }
            if crate::qa() {
                native::property(pane.hwnd as _, "ListFirst", range.start + 1);
            }
            range
                .filter_map(|index| {
                    let &slot = data.visible.get(index)?;
                    let record = data.rows.get(slot)?;
                    let card = &record.card;
                    let current = data.selected == Some(slot);
                    let cursor = pane.session.cursor == index;
                    let mark = if card.flags > 0 {
                        format!("{} 项标记", card.flags)
                    } else {
                        "无标记".into()
                    };
                    let date = if record.at.is_empty() {
                        format!("版本 {}", card.version)
                    } else {
                        record.at[5..].into()
                    };
                    let owner = weak.clone();
                    Some(
                        col()
                            .id(("result", slot))
                            .h(px(84.))
                            .w_full()
                            .justify_center()
                            .gap(px(3.))
                            .border_b_1()
                            .border_color(rgb(LINE))
                            .relative()
                            .when(current || cursor, |el| {
                                el.child(
                                    div()
                                        .absolute()
                                        .top(px(9.))
                                        .bottom(px(9.))
                                        .left_0()
                                        .w(px(3.))
                                        .bg(rgb(TEAL)),
                                )
                            })
                            .pl(px(18.))
                            .pr(px(15.))
                            .cursor_pointer()
                            .bg(rgb(if current {
                                TINT
                            } else if cursor {
                                MIST
                            } else {
                                PAPER
                            }))
                            .hover(|v| v.bg(rgb(0xedf6f5)))
                            .child(
                                row()
                                    .justify_between()
                                    .gap(px(6.))
                                    .child(
                                        heading(card.title.clone())
                                            .text_size(px(14.))
                                            .truncate()
                                            .flex_1(),
                                    )
                                    .child(label(mark).text_color(rgb(if card.flags > 0 {
                                        0xa4541a
                                    } else {
                                        QUIET
                                    }))),
                            )
                            .child(label(format!("{}    {}", card.id, card.site)).truncate())
                            .child(label(date))
                            .on_click(move |_, window, cx| {
                                let _ = owner.update(cx, |this, cx| {
                                    if !matches!(&this.session.page,Page::Reports(r)
                                if r.generation==generation&&r.visible.get(index)==Some(&slot))
                                    {
                                        return;
                                    }
                                    this.session.select(index);
                                    this.focus(window, cx);
                                    this.arm(cx);
                                });
                            }),
                    )
                })
                .collect()
        })
        .track_scroll(&self.scroll)
        .flex_1()
        .min_h_0()
        .w_full()
        .into_any_element()
    }
    fn detail(&self, s: &Search, cx: &mut Context<Self>) -> Div {
        let panel = col().flex_1().min_w_0().h_full().overflow_hidden();
        if s.masked && s.report.is_some() {
            let remain = s
                .expires
                .unwrap_or_default()
                .saturating_sub(crate::now())
                .div_ceil(1000);
            return panel
                .justify_center()
                .items_center()
                .gap(px(12.))
                .child(icon("eye-off", 26., TEAL))
                .child(heading("报告内容已遮挡"))
                .child(label(format!("原阅读时间继续计算，{remain} 秒后清除")))
                .child(
                    Button::new("reveal")
                        .primary()
                        .label("继续阅读")
                        .on_click(cx.listener(|this, _, window, cx| {
                            if let Page::Reports(r) = &mut this.session.page {
                                r.reveal(crate::now());
                            }
                            this.focus(window, cx);
                            this.arm(cx);
                        })),
                );
        }
        let Some(report) = s.shown() else {
            let (title, help) = if s.loading {
                ("正在读取报告", "按 Esc 可取消本次读取。")
            } else if !s.notice.is_empty() {
                (s.notice, "选择列表中的报告可发起新的阅读。")
            } else if s.source == Source::Blocked {
                ("来源不可用", "连接和阅读权限恢复后可重新检索。")
            } else if s.empty_online_catalog() {
                ("来源目录为空", "当前没有可供检索的报告。")
            } else if s.visible.is_empty() && s.source != Source::Waiting {
                ("没有找到相关报告", "试试其他关键词，或重置筛选条件。")
            } else {
                ("选择一份报告", "可用方向键浏览，按 Enter 打开只读详情。")
            };
            return panel
                .justify_center()
                .items_center()
                .gap(px(10.))
                .child(
                    row()
                        .justify_center()
                        .size(px(52.))
                        .rounded(px(16.))
                        .bg(rgb(TINT))
                        .child(icon("file-search", 26., TEAL)),
                )
                .child(heading(title))
                .child(label(help).text_size(px(13.)));
        };
        let remain = s
            .expires
            .unwrap_or_default()
            .saturating_sub(crate::now())
            .div_ceil(1000);
        let head =
            col()
                .gap(px(5.))
                .p(px(20.))
                .flex_shrink_0()
                .child(
                    row()
                        .justify_between()
                        .gap(px(8.))
                        .child(
                            heading(report.title.clone())
                                .text_size(px(18.))
                                .line_height(px(26.))
                                .truncate()
                                .flex_1(),
                        )
                        .child(Button::new("hide").ghost().label("结束阅读").on_click(
                            cx.listener(|this, _, window, cx| {
                                this.session.cancel();
                                this.arm(cx);
                                this.focus(window, cx);
                            }),
                        )),
                )
                .child(label(format!(
                    "{}    ·    {}    ·    {}",
                    report.id, report.origin, report.sample
                )))
                .child(label(format!(
                    "{}    ·    版本 {}",
                    report.at, report.version
                )))
                .child(
                    row()
                        .gap(px(6.))
                        .child(icon("clock", 14., TEAL))
                        .child(label(format!("{remain} 秒后清除详情")).text_color(rgb(TEAL))),
                );
        let header = row()
            .gap(px(7.))
            .h(px(35.))
            .bg(rgb(MIST))
            .px(px(20.))
            .flex_shrink_0()
            .child(label("检验项目").flex_1())
            .child(label("结果").w(px(79.)))
            .child(label("单位").w(px(78.)))
            .child(label("参考区间").w(px(100.)));
        let table = col()
            .id(("details", s.ticket as usize))
            .flex_1()
            .min_h_0()
            .children(report.rows.iter().map(finding))
            .overflow_y_scrollbar();
        panel.child(head).child(header).child(table)
    }
}

fn finding(r: &Finding) -> Div {
    let color = match r.flag.as_str() {
        "H" | "A" => 0xa54a1b,
        "L" => 0x215ca6,
        _ => INK,
    };
    let flag = match r.flag.as_str() {
        "H" => " ↑",
        "L" => " ↓",
        "A" => " *",
        "N" => "",
        _ => " ?",
    };
    row()
        .gap(px(7.))
        .px(px(20.))
        .py(px(10.))
        .border_b_1()
        .border_color(rgb(LINE))
        .flex_shrink_0()
        .child(
            col()
                .flex_1()
                .min_w_0()
                .child(div().child(r.name.clone()))
                .child(label(r.code.clone())),
        )
        .child(
            div()
                .text_color(rgb(color))
                .font_weight(FontWeight::SEMIBOLD)
                .w(px(79.))
                .child(format!("{}{flag}", r.value)),
        )
        .child(label(r.unit.clone()).w(px(78.)))
        .child(label(r.reference.clone()).w(px(100.)))
}
