use super::*;
use crate::state::{can_view, identity_key};

pub(super) fn stack(c: &mut Canvas, s: &State, f: &Frame) {
    let z = scale(s);
    let w = f.width;
    let back = rect(16., 16., 32., 32.);
    control(c, back, Action::Back, true, 16., 0, |c| {
        c.icon("arrow-left", centered(back, 16.), 1.75, WHITE);
    });
    let title = match s.panel {
        "settings" => "灵动岛设置",
        "activities" => "活动托盘",
        _ if s.unavailable() => "详情已保护",
        _ => "来源详情",
    };
    let header_h = (20. * z).max(32.);
    Text::new(15., 20., 600, WHITE, z).spaced(-0.2).put(
        c,
        title,
        rect(56., 16., w - 112., header_h),
        Left,
    );
    close(c, rect(w - 48., header_h / 2., 32., 32.), Action::Collapse);

    let footer_h = (18. * z + 12.).max(32.);
    let bottom = f.height - footer_h - 16.;
    let view = rect(16., 28. + header_h, w - 32., bottom - header_h - 40.);
    let area = rect(view.x, view.y - c.ink.scroll, view.w, view.h);
    c.save();
    c.clip_scroller(view);
    if f.content.scale != 1. {
        c.snap_origin(view);
    }
    let mut y = match s.panel {
        "settings" => settings(c, s, area, z),
        _ if s.unavailable() => {
            c.icon(
                "eye-off",
                rect(16., area.y + 12., 24., 24.),
                1.75,
                SECONDARY,
            );
            Text::body(z).paragraph(c, privacy(s), 52., area.y + 12., area.w - 36.)
        }
        "activities" => activities(c, s, area, z),
        _ => details(c, s, area, z),
    };
    if !s.unavailable() && !route(s).is_empty() {
        let style = Text::new(11., 14., 500, WHITE, z);
        y = style.paragraph(c, route(s), area.x, y + 16., area.w) + 4.;
    }
    c.restore();
    scrollbar(c, view, y - area.y, SEPARATOR);

    if s.panel == "details" && s.primary().is_some() && !s.unavailable() {
        let r = rect(16., bottom + footer_h / 2. - 16., 32., 32.);
        control(c, r, Action::Follow, true, 16., FILL, |c| {
            c.icon(
                if s.followed() {
                    "bookmark-check"
                } else {
                    "bookmark"
                },
                centered(r, 18.),
                1.75,
                WHITE,
            );
        });
        source_button(c, s, w - 16., bottom + footer_h / 2., w - 76.);
    } else {
        let button = Text::button(z);
        let width = (button.measure(c, "完成") + 28.).max(64.);
        let r = rect(w - 16. - width, bottom, width, footer_h);
        let note = if s.panel == "activities" {
            format!("{} 项来源动态", s.items.len())
        } else {
            "仅本地展示设置".into()
        };
        Text::caption(z)
            .baseline(
                if note.is_ascii() || note.chars().any(|ch| ch.is_ascii_digit()) {
                    -1.
                } else {
                    0.
                },
            )
            .put(c, &note, rect(16., bottom, w - width - 44., footer_h), Left);
        control(c, r, Action::Escape, true, 16., FILL, |c| {
            button.put(c, "完成", r, Center)
        });
    }
}

fn settings(c: &mut Canvas, s: &State, area: Rect, z: f64) -> f64 {
    let x = area.x;
    let w = area.w;
    let status = match s.connection {
        "online" => "已连接",
        "incompatible" => "协议不兼容",
        "connecting" => "等待连接",
        _ => "离线",
    };
    let title = Text::button(z);
    let value = Text::body(z);
    let mut y = Text {
        color: WHITE,
        ..value
    }
    .paragraph(c, &format!("消息源：{status}"), x, area.y, w)
        + 8.;
    let row = |c: &mut Canvas, y: f64, label: &str, description: &str, a: Action| {
        let r = rect(x, y, w, (16. + title.line).max(36.));
        control(c, r, a, true, 12., CARD, |c| {
            let left = title.measure(c, label).min(w * 0.58);
            title.put(c, label, rect(x + 12., y, left + 1., r.h), Left);
            c.save();
            c.proportional_numbers();
            value.put(
                c,
                description,
                rect(x + left + 24., y, w - left - 36., r.h),
                Right,
            );
            c.restore();
        });
        y + r.h + 8.
    };
    y = row(
        c,
        y,
        "停靠模式",
        if s.settings["dock"] == "notch" {
            "A · 贴顶"
        } else {
            "B · 悬浮"
        },
        Action::Toggle("dock"),
    );
    y = row(
        c,
        y,
        "紧凑中央区域",
        if s.settings["compactText"] == true {
            "单行文字"
        } else {
            "留白 124"
        },
        Action::Toggle("compactText"),
    );
    y = motion_choice(c, s, rect(x, y, w, 0.), z) + 8.;
    for (key, label) in [
        ("reduced", "减弱动效"),
        ("backgroundDark", "深色背景描边"),
        ("hideIdle", "完全隐藏静默岛"),
    ] {
        y = row(
            c,
            y,
            label,
            if s.settings[key] == true {
                "开启"
            } else {
                "关闭"
            },
            Action::Toggle(key),
        );
    }
    if let Some(a) = s.primary().filter(|_| !s.unavailable()) {
        y = row(
            c,
            y,
            if s.muted() {
                "取消静音此来源"
            } else {
                "静音此来源"
            },
            string(&a["identity"]["source"]),
            Action::Mute,
        );
    }
    let columns = if w < 286. || z > 1.4 { 1 } else { 3 };
    let slot = (w + 8.) / columns as f64;
    let h = 16. + title.line;
    for (i, (label, ms)) in [
        ("勿扰 30 分钟", 1800000),
        ("勿扰 1 小时", 3600000),
        ("到明天", 0),
    ]
    .into_iter()
    .enumerate()
    {
        let r = rect(
            x + (i % columns) as f64 * slot,
            y + (i / columns) as f64 * (h + 8.),
            slot - 8.,
            h,
        );
        control(c, r, Action::Quiet(ms), true, 16., FILL, |c| {
            title.put(c, label, r, Center)
        });
    }
    y += (3 / columns) as f64 * (h + 8.);
    Text::caption(z).paragraph(
        c,
        "只影响当前会话的普通预览；重要来源仍会提醒，不改变临床通知流程",
        x,
        y,
        w,
    )
}

fn motion_choice(c: &mut Canvas, s: &State, area: Rect, z: f64) -> f64 {
    let x = area.x;
    let w = area.w;
    let caption = Text::new(11., 17.6, 400, WHITE, z);
    let current = match s.motion_preference {
        "full" => "完整动效（仅此应用）",
        "reduced" => "减弱动效",
        _ => "跟随系统",
    };
    let h = (caption.line + 10.).max(32.);
    let width = (110. * z + 38.).min(w);
    let wrap = w - width < 88. * z;
    caption.put(c, "灵动岛动效模式", rect(x, area.y, w, h), Left);
    let r = rect(
        x + w - width,
        area.y + if wrap { h + 6. } else { 0. },
        width,
        h,
    );
    control(c, r, Action::MotionMenu, true, 8., 0, |c| {
        // Clip the fill to the midline of the white border so the card
        // does not show through its antialiased outer corners.
        let r = c.aligned_box(r);
        c.rect(inset(r, 0.5), 7.5, CARD);
        c.border(r, 8., WHITE, 1.);
        caption
            .baseline(1.)
            .put(c, current, rect(r.x + 13., r.y, r.w - 29., h), Left);
        c.menu_arrow(r, WHITE);
    });
    let reason = if s.settings["reduced"] == true || s.motion_preference == "reduced" {
        "应用已选择减弱动效"
    } else if s.motion_preference == "full" {
        "完整动效 · 仅本应用覆盖系统减弱偏好"
    } else if s.reduced {
        "跟随 Windows：系统动画效果已关闭"
    } else {
        "跟随系统：完整动效已生效"
    };
    let muted = Text {
        color: 0xffffffd9,
        ..caption
    };
    let y = muted.paragraph(c, reason, x, r.y + r.h + 6., w);
    muted.paragraph(
        c,
        "默认尊重系统偏好；选择完整动效不修改 Windows 设置，随时可切回",
        x,
        y + 6.,
        w,
    )
}

fn activities(c: &mut Canvas, s: &State, area: Rect, z: f64) -> f64 {
    let h = 20. + 32. * z;
    let x = area.x;
    let w = area.w;
    let title = Text::button(z);
    let sub = Text::new(11., 14., 500, SECONDARY, z);
    let mut y = area.y;
    let mut entry = |id: String, icon: &str, label: &str, note: &str| {
        let r = rect(x, y, w, h);
        control(c, r, Action::Choose(id), true, 12., CARD, |c| {
            c.icon(icon, rect(x + 12., y + h / 2. - 10., 20., 20.), 1.75, WHITE);
            c.save();
            c.proportional_numbers();
            title.elide(c, label, rect(x + 44., y + 8., w - 84., title.line));
            let dy = if note.chars().any(|ch| ch.is_ascii_alphanumeric()) {
                -1.
            } else {
                0.
            };
            sub.baseline(dy).elide(
                c,
                note,
                rect(x + 44., y + 12. + title.line, w - 84., sub.line),
            );
            c.restore();
            c.icon(
                "chevron-right",
                rect(x + w - 28., y + h / 2. - 8., 16., 16.),
                1.75,
                WHITE,
            );
        });
        y += h + 8.;
    };
    let note = if s.timer.status == "idle" {
        "个人工具".into()
    } else {
        timer_text(s.timer.remaining)
    };
    entry("timer".into(), "timer", "个人番茄钟", &note);
    for item in s.ordered() {
        if s.connection == "online" && can_view(item, &s.settings) {
            let label = excerpt(string(&item["compact"]), 24);
            let note = format!(
                "{} · {}",
                string(&item["identity"]["source"]),
                stamp(&item["sourceAt"])
            );
            entry(identity_key(item), scenario(item), &label, &note);
        } else {
            entry(identity_key(item), "eye-off", "新消息", "详情已保护");
        }
    }
    y - 8.
}

fn details(c: &mut Canvas, s: &State, area: Rect, z: f64) -> f64 {
    let Some(a) = s.primary() else {
        return area.y;
    };
    let x = area.x;
    let w = area.w;
    let mut y = area.y;
    let caption = Text::new(11., 14., 400, SECONDARY, z);
    let body = Text::body(z);
    let campus = string(&a["identity"]["campus"]);
    // The two flex items are ordinary caption text. Tabular figures are
    // enabled separately on timestamps and provenance below this line.
    c.save();
    c.proportional_numbers();
    let right = caption.measure(c, campus);
    caption
        .baseline(-1.)
        .at(c, string(&a["patient"]), x, y, w - right - 12.);
    caption
        .baseline(-1.)
        .put(c, campus, rect(x, y, w, caption.line), Right);
    c.restore();
    y = body.paragraph(c, string(&a["body"]), x, y + caption.line + 12., w) + 12.;
    let status = if s.stale() {
        "上次记录（非当前）"
    } else {
        string(&a["sourceState"])
    };
    let lines = body.lines(c, status, w - 24.);
    let height = 20. + body.line * lines.len() as f64;
    c.rect(rect(x, y, w, height), 10., CARD);
    for (i, line) in lines.iter().enumerate() {
        Text {
            color: WHITE,
            ..body
        }
        .at(c, line, x + 12., y + 10. + i as f64 * body.line, w - 24.);
    }
    y += height + 12.;
    if let Some(fields) = a["fields"].as_array() {
        // The grid allocates the first column in layout units, before
        // scaling and quarter-pixel glyph placement in the second column.
        let dx = layout_px((w - 12.) * 0.4) + 12.;
        for field in fields {
            let label_end = caption.paragraph(c, string(&field["label"]), x, y, dx - 12.);
            let value_end = Text {
                color: WHITE,
                ..caption
            }
            .paragraph(c, string(&field["value"]), x + dx, y, w - dx);
            let time = format!("来源时间 {}", stamp(&field["at"]));
            y = caption
                .baseline(-1.)
                .paragraph(c, &time, x + dx, value_end + 4., w - dx)
                .max(label_end)
                + 8.;
            c.rect(rect(x, y, w, 1.), 0., SEPARATOR);
            y += 9.;
        }
        y -= 8.;
    }
    y += 12.;
    for line in [
        format!("来源事件 {}", stamp(&a["sourceAt"])),
        format!("最近成功同步 {}", stamp(&a["syncedAt"])),
        format!(
            "就诊 {} · 来源快照 r{}",
            string(&a["identity"]["encounter"]),
            a["version"]
        ),
    ] {
        y = caption.paragraph(c, &line, x, y, w) + 4.;
    }
    if s.opened() {
        y = caption.paragraph(c, "本地已打开此版本 · 不代表临床确认", x, y + 8., w) + 4.;
    }
    y = Text::caption(z).paragraph(c, string(&a["guard"]), x, y + 8., w);
    if s.stale() {
        y += 12.;
        c.icon("wifi-off", rect(x, y, 16., 16.), 1.75, YELLOW);
        let style = Text {
            color: YELLOW,
            ..caption
        };
        style.at(c, "来源未重新核实", x + 24., y, w - 24.);
        let width = style.measure(c, "重新读取") + 18.;
        let r = rect(x, y + style.line + 8., width, (style.line + 10.).max(32.));
        control(c, r, Action::Refresh, true, 6., 0, |c| {
            c.stroke(r, 6., 1., YELLOW);
            style.put(c, "重新读取", r, Center);
        });
        y = r.y + r.h;
    }
    y
}

// Keep the picker on the same event loop: source revocation and timer expiry
// must continue even while a user is deciding which preference to select.
pub(super) fn picker(c: &mut Canvas, s: &State, f: &Frame) {
    c.hits.clear();
    let z = scale(s);
    let w = (196. * z).min(f.width - 32.);
    let h = (32. * z).min((f.height - 16.) / 3.);
    let x = f.width - 16. - w;
    let y = (f.height - 3. * h) * 0.5;
    let panel = rect(x - 4., y - 4., w + 8., 3. * h + 8.);
    c.rect(panel, 12., 0x252529ff);
    c.stroke(panel, 12., 1., 0xffffff55);
    for (i, (mode, label)) in [
        ("system", "跟随系统"),
        ("full", "完整动效（仅此应用）"),
        ("reduced", "减弱动效"),
    ]
    .into_iter()
    .enumerate()
    {
        let r = rect(x, y + i as f64 * h, w, h);
        let a = Action::Motion(mode);
        let highlighted = c.ink.focus.as_ref() == Some(&a) || c.ink.hover.as_ref() == Some(&a);
        control(c, r, a, true, 8., if highlighted { BLUE } else { 0 }, |c| {
            if s.motion_preference == mode {
                c.icon(
                    "check",
                    rect(x + 6., r.y + h * 0.5 - 8., 16., 16.),
                    2.,
                    WHITE,
                );
            }
            Text::new(13., 18., 500, WHITE, z).put(c, label, rect(x + 28., r.y, w - 32., h), Left);
        });
    }
}
