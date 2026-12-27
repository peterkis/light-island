use super::*;
use feedback::{digits, digits_width};

fn timer_ring(c: &mut Canvas, s: &State, r: Rect) {
    let p = if s.timer.duration > 0. {
        s.timer.remaining / s.timer.duration
    } else {
        0.
    };
    c.progress(crate::icon_atlas::Ring::Timer, r, p, accent(s), 0.);
}

fn identity(c: &mut Canvas, s: &State, r: Rect, size: f64) {
    let name = scenario(s.primary().unwrap_or(&Value::Null));
    let color = accent(s);
    if c.source_mark(name, r, color) {
        return;
    }
    c.source_plate(r, CARD);
    c.icon(name, centered(r, size), 1.75, color);
}

// Inline-flex aligns the numeric slot with the text baseline. The two
// line boxes have different leading; round the Segoe UI Variable Text
// ascent and descent (font units per em) before distributing that space.
fn badge_baseline(size: f64, line: f64) -> f64 {
    let ascent = (size * 2210. / 2048.).round();
    let descent = (size * 514. / 2048.).round();
    let leading = |height: f64| ((height - ascent - descent) / 2.).floor();
    leading(line) - leading(layout_px(size * 1.18))
}

pub(super) fn compact(c: &mut Canvas, s: &State, f: &Frame) {
    let z = scale(s);
    let cy = f.height / 2.;
    let right = f.width - 12.;
    let timer = timer_selected(s);
    // Offline summaries are allowed only for objects this viewer can still see.
    let protected = s
        .primary()
        .is_some_and(|a| !crate::state::can_view(a, &s.settings));
    let time = timer_text(s.timer.remaining);
    let text = Text::new(13., 16., 600, WHITE, z);
    control(
        c,
        rect(0., 0., f.width, f.height),
        Action::Expand,
        true,
        0.,
        0,
        |c| {
            if timer {
                timer_ring(c, s, rect(12., cy - 12., 24., 24.));
            } else if protected {
                c.icon("eye-off", rect(12., cy - 8., 16., 16.), 1.75, accent(s));
            } else if let Some(a) = s.primary() {
                c.icon(scenario(a), rect(12., cy - 8., 16., 16.), 1.75, accent(s));
            }
            if s.settings["compactText"] == true {
                let label = if protected {
                    "新消息".into()
                } else if timer {
                    format!("个人专注 {time}")
                } else {
                    s.primary()
                        .map_or("协作动态", |a| string(&a["compact"]))
                        .into()
                };
                let viewport = rect(44., cy - text.line / 2., f.width - 104., text.line);
                // Unlike the trailing counter, the center line uses proportional
                // figures. A different digit advance changes the traversal length.
                c.save();
                c.proportional_numbers();
                let width = text.measure(c, &label).max(viewport.w);
                let offset = c.feedback.marquee(
                    &label,
                    s.hovered || s.focus_within,
                    c.ink.now,
                    width.round() - viewport.w,
                );
                c.clip(viewport);
                text.put(
                    c,
                    &label,
                    rect(viewport.x - offset, viewport.y, width, viewport.h),
                    Center,
                );
                c.restore();
            }
            let top = cy - text.line / 2.;
            if protected {
                text.put(c, "•••", rect(12., top, f.width - 24., text.line), Right);
            } else if timer {
                let left = right - digits_width(c, &time, text.size);
                c.save();
                c.clock_figures();
                digits(c, &time, left, top, text.size);
                c.restore();
            } else {
                let count = s.items.len().max(1).to_string();
                let unit = text.measure(c, " 项");
                let width = digits_width(c, &count, text.size) + unit;
                let factor = c.feedback.badge_scale();
                if factor > 0. {
                    c.save();
                    // CountBadge has its own raster origin while its press
                    // spring is mounted. Snap the leading edge before scaling,
                    // then return to inline layout as the transform clears.
                    let left = right - width;
                    let origin = if factor == 1. {
                        left
                    } else {
                        c.aligned_box(rect(left, 0., width, text.line)).x
                    };
                    c.translate(origin + width / 2., cy);
                    c.scale(factor, factor);
                    let dy = badge_baseline(text.size, text.line);
                    digits(c, &count, -width / 2., -text.line / 2. + dy, text.size);
                    // The unit follows the fixed digit slots. Right-aligning
                    // it would measure a second, scaled advance and shift
                    // the CJK glyph by a quarter pixel during the reveal.
                    text.put(
                        c,
                        " 项",
                        rect(width / 2. - unit, -text.line / 2., unit + 1., text.line),
                        Left,
                    );
                    c.restore();
                }
            }
        },
    );
}

pub(super) fn alert(c: &mut Canvas, s: &State, f: &Frame) {
    let a = s.primary().unwrap_or(&Value::Null);
    let z = scale(s);
    let w = f.width;
    let cy = f.height / 2.;
    let title = if s.unavailable() {
        "新消息".into()
    } else {
        excerpt(string(&a["title"]), 24)
    };
    let body = if s.unavailable() {
        "点击查看授权入口".into()
    } else {
        excerpt(string(&a["body"]), 60)
    };
    let action = if s.unavailable() {
        Action::Expand
    } else {
        Action::OpenSource
    };
    control(
        c,
        rect(20., 16., w - 116., f.height - 32.),
        action,
        true,
        0.,
        0,
        |c| {
            let art = rect(20., cy - 22., 44., 44.);
            stagger_group(c, f, 0, art, Group::Artwork, |c| identity(c, s, art, 24.));
            let width = w - 172.;
            let main = Text::new(15., 20., 600, WHITE, z).spaced(-0.2);
            let sub = Text::body(z);
            let lines = sub.lines(c, &body, width);
            let top = cy - (main.line + sub.line * lines.len().min(2) as f64) / 2.;
            stagger(c, f, 1, |c| {
                main.elide(c, &title, rect(76., top, width, main.line))
            });
            stagger(c, f, 2, |c| {
                if f.shape.shift != 0. {
                    c.clip_text(rect(76., top + main.line, width, sub.line * 2.));
                }
                for (i, line) in lines.iter().take(2).enumerate() {
                    let y = top + main.line + i as f64 * sub.line;
                    if i == 1 && lines.len() > 2 {
                        sub.elide(c, &format!("{line}…"), rect(76., y, width, sub.line));
                    } else {
                        sub.at(c, line, 76., y, width);
                    }
                }
            });
        },
    );
    Text::caption(z).baseline(-1.).put(
        c,
        &stamp(&a["sourceAt"]),
        rect(w - 155., cy - 28., 135., 14. * z),
        Right,
    );
    close(c, rect(w - 88., cy - 4., 32., 32.), Action::Dismiss);
    let more = rect(w - 52., cy - 4., 32., 32.);
    control(c, more, Action::Expand, true, 16., 0, |c| {
        c.icon("chevron-down", centered(more, 12.), 1.75, SECONDARY);
    });
}

pub(super) fn rich(c: &mut Canvas, s: &State, f: &Frame) {
    let a = s.primary().unwrap_or(&Value::Null);
    let z = scale(s);
    let w = f.width;
    let timer = timer_selected(s);
    let tool = timer && !s.unavailable();
    let head_y = 18. + 10. * z;
    let footer_h = if tool { 44. } else { (18. * z + 12.).max(44.) };
    let footer_y = f.height - 18. - footer_h / 2.;
    let region_top = 30. + 20. * z;
    let region_h = (f.height - footer_h - 30. - region_top).max(0.);
    stagger_group(c, f, 0, rect(0., 0., w, region_top), Group::WithText, |c| {
        let name = if s.unavailable() {
            "协作动态"
        } else if timer {
            "个人番茄钟"
        } else {
            string(&a["identity"]["source"])
        };
        let time = if timer {
            "个人工具".into()
        } else {
            stamp(&a["sourceAt"])
        };
        let icon = if timer { "timer" } else { scenario(a) };
        // The CJK fallback has a different ascent. Keep its optical offset
        // proportional to text zoom, independent of the physical DPI.
        let caption = |s: &str| Text::caption(z).baseline(if s.is_ascii() { -1. } else { z - 1. });
        // The flex row first reserves a whole number of 1/64-DIP units.
        // Draw from the resulting leading edge, even during parent scaling.
        let width = (caption(&time).measure(c, &time) * 64.).ceil() / 64.;
        c.icon(icon, rect(20., head_y - 10., 20., 20.), 1.75, accent(s));
        caption(name).elide(c, name, rect(48., 18., w - 112. - width, 20. * z));
        caption(&time).put(c, &time, rect(w - 56. - width, 18., width, 20. * z), Left);
        close(c, rect(w - 48., head_y - 16., 32., 32.), Action::Collapse);
    });
    stagger_group(
        c,
        f,
        1,
        rect(20., region_top - 12., w - 40., region_h + 24.),
        Group::WithText,
        |c| {
            let enlarged = z > 1.;
            let mut cy = region_top + region_h / 2.;
            if enlarged {
                c.save();
                c.clip_scroller(rect(20., region_top, w - 40., region_h));
                cy = region_top + 26. - c.ink.scroll;
            }
            let art = rect(20., cy - 26., 52., 52.);
            if tool {
                timer_ring(c, s, art);
                let finished = s.timer.status == "running" && s.timer.remaining <= 0.;
                let caption = match s.timer.status {
                    "paused" => "已暂停",
                    "idle" => "准备开始",
                    _ if finished => "本轮计时结束",
                    _ => "专注进行中",
                };
                let top = if enlarged {
                    region_top - c.ink.scroll
                } else {
                    cy - (34. * 1.18 + 18.) * z / 2.
                };
                let alpha = c.feedback.timer_opacity(c.ink.now, finished);
                c.save();
                c.clock_figures();
                c.alpha(alpha);
                digits(c, &timer_text(s.timer.remaining), 84., top, 34. * z);
                c.restore();
                Text::caption(z).baseline(z).put(
                    c,
                    caption,
                    rect(84., top + 34. * 1.18 * z, w - 104., 18. * z),
                    Left,
                );
                if enlarged {
                    c.feedback.scroll_max = ((34. * 1.18 + 18.) * z - region_h).max(0.);
                }
            } else {
                identity(c, s, art, 28.);
                let title = if s.unavailable() {
                    "详情已保护".into()
                } else {
                    excerpt(string(&a["title"]), 24)
                };
                let info = if s.unavailable() {
                    privacy(s)
                } else if s.stale() {
                    "状态暂未更新"
                } else {
                    string(&a["sourceState"])
                };
                let heading = Text::new(17., 22., 600, WHITE, z).spaced(-0.3).baseline(1.);
                if enlarged {
                    let y = region_top - c.ink.scroll;
                    let next = heading.paragraph(c, &title, 84., y, w - 104.);
                    let end = Text::body(z).paragraph(c, info, 84., next + 4., w - 104.);
                    c.feedback.scroll_max = (end - y - region_h).max(0.);
                } else {
                    heading.elide(c, &title, rect(84., cy - 22., w - 104., heading.line));
                    Text::body(z).elide(c, info, rect(84., cy + 4., w - 104., 18.));
                }
            }
            if enlarged {
                c.restore();
            }
        },
    );
    stagger_group(
        c,
        f,
        2,
        rect(20., footer_y - footer_h / 2., w - 40., footer_h),
        if tool {
            Group::Artwork
        } else {
            Group::WithText
        },
        |c| {
            let utility = rect(20., footer_y - 22., 44., 44.);
            control(c, utility, Action::Stack, true, 22., 0, |c| {
                c.icon("ellipsis", centered(utility, 20.), 1.75, WHITE);
            });
            if tool {
                let (verb, icon) = match s.timer.status {
                    "running" if s.timer.remaining > 0. => ("pause", "pause"),
                    "paused" => ("resume", "play"),
                    _ => ("start", "play"),
                };
                for (right, action, name, size, enabled) in [
                    (120., verb, icon, 20., true),
                    (64., "end", "square", 18., s.timer.status != "idle"),
                ] {
                    let r = rect(w - right, footer_y - 22., 44., 44.);
                    control(c, r, Action::Personal(action), enabled, 22., FILL, |c| {
                        c.icon(name, centered(r, size), 1.75, WHITE);
                    });
                }
            } else {
                let (label, action, right) = if s.unavailable() {
                    ("查看连接状态", Action::Settings, w - 20.)
                } else {
                    (
                        "详情",
                        Action::Details,
                        source_button(c, s, w - 20., footer_y, w - 152.) - 12.,
                    )
                };
                let style = Text::button(z);
                let width = (style.measure(c, label) + 28.).max(64.);
                let height = (style.line + 12.).max(32.);
                let r = rect(right - width, footer_y - height / 2., width, height);
                control(c, r, action, true, 16., FILL, |c| {
                    style.put(c, label, r, Center)
                });
            }
        },
    );
}
