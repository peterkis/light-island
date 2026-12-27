//! The inline reader and the independent source window share the same rows.
//! Flags come from the synthetic source. Range graphics never infer severity.
use super::*;
use crate::motion::cubic_bezier;

const META: Color = 0xebebf5b8;
const ERROR: Color = 0xff8179ff;

pub(super) fn paint(c: &mut Canvas, s: &State, f: &Frame) {
    // Invalidation also discards outgoing snapshots in the scene. Keep the
    // drawing boundary fail-closed if a reader loses its live source.
    if f.surface != Surface::LabDone && (s.primary().is_none() || s.unavailable() || s.stale()) {
        return;
    }
    match f.surface {
        Surface::LabAlert => alert(c, s, f),
        Surface::LabSum => summary(c, s, f),
        Surface::LabRead => paper(c, s, f),
        Surface::LabDone => done(c, s, f),
        _ => {}
    }
}
fn tile(c: &mut Canvas, r: Rect, small: bool) {
    if small && c.lab_mark(r) {
        return;
    }
    c.gradient(
        r,
        if small { 5. } else { 10. },
        145.,
        0x3b9bffff,
        0x14c4bdff,
    );
    c.icon(
        "flask-conical",
        centered(r, if small { 12. } else { 24. }),
        1.75,
        WHITE,
    );
}
fn alert(c: &mut Canvas, s: &State, f: &Frame) {
    let z = scale(s);
    let cy = f.height / 2.;
    let count = s
        .primary()
        .and_then(|a| a["labRef"]["abnormalCount"].as_u64())
        .unwrap_or(0);
    let label = if count == 0 {
        "全部正常".into()
    } else {
        format!("{count} 项异常")
    };
    let w = (f.width - 126.).max(0.);
    let heading = Text::new(15., 21., 600, WHITE, z);
    let lines = heading.lines(c, "检验报告已出", w.max(heading.size));
    let title_height = heading.line * lines.len() as f64;
    let title_y = cy - (title_height + layout_px(18.2 * z)) * 0.5;
    // While the shell is narrow, the heading wraps before the new
    // layout mounts. Anchor the whole stack to its snapped first line.
    let heading = heading.baseline(if lines.len() == 1 { -1. } else { 0. });
    control(
        c,
        rect(0., 0., f.width, f.height),
        Action::Load,
        true,
        0.,
        0,
        |c| {
            let art = rect(20., cy - 22., 44., 44.);
            stagger_group(c, f, 0, art, Group::Artwork, |c| tile(c, art, false));
            stagger_plane(
                c,
                f,
                1,
                rect(76., title_y, w.max(heading.size), title_height),
                |c| {
                    for (i, line) in lines.iter().enumerate() {
                        heading.at(
                            c,
                            line,
                            76.,
                            title_y + i as f64 * heading.line,
                            w.max(heading.size),
                        );
                    }
                },
            );
            stagger_plane(
                c,
                f,
                2,
                rect(
                    76.,
                    title_y + title_height - 1.,
                    w,
                    layout_px(18.2 * z) + 2.,
                ),
                |c| {
                    let body = Text::new(13., 18.2, 600, META, z);
                    let x = 76.;
                    if w <= 0. {
                        return;
                    }
                    let y = title_y + title_height - 1.;
                    c.save();
                    c.clip_text(rect(x, y, w, body.line + 2.));
                    let intro = "血常规 肝功能 CRP　";
                    let dx = body.measure(c, intro);
                    body.at(c, intro, x, y, w);
                    Text::new(13., 18.2, 900, if count == 0 { META } else { ORANGE }, z).at(
                        c,
                        &label,
                        x + dx,
                        y,
                        w - dx,
                    );
                    c.restore();
                },
            );
            stagger_group(
                c,
                f,
                3,
                rect(88. + w, cy - 9., 18., 18.),
                Group::Artwork,
                |c| {
                    c.icon(
                        "arrow-right",
                        rect(88. + w, cy - 9., 18., 18.),
                        2.,
                        SECONDARY,
                    )
                },
            );
        },
    );
}

fn meta(report: &Value, specimen: bool) -> String {
    let specimen = if specimen {
        format!("{}　", string(&report["specimen"]))
    } else {
        String::new()
    };
    format!(
        "{}　{} {} 岁　{specimen}{} 出具",
        string(&report["maskedName"]),
        string(&report["sex"]),
        report["age"],
        string(&report["reportedAt"])
    )
}

fn button(c: &mut Canvas, r: Rect, z: f64, label: &str, a: Action, enabled: bool) {
    let (fill, color, before, after) = match a {
        Action::Read | Action::Load => (BLUE, BLACK, "", ""),
        Action::Burn => (0xff453a2e, ERROR, "flame", ""),
        Action::Reveal => (FILL, WHITE, "eye-off", ""),
        Action::OpenSource if label == "完整报告" => (FILL, WHITE, "", "arrow-up-right"),
        _ => (FILL, WHITE, "", ""),
    };
    let style = Text::button(z);
    let icon = if before == "eye-off" { 22. } else { 15. };
    let gap = icon + 6.;
    // The centered button is sized by the grid, unlike the footer buttons.
    // Snap its paint and hit rectangle together at fractional row positions.
    let r = if a == Action::Reveal { c.snap(r) } else { r };
    control(c, r, a, enabled, 16., fill, |c| {
        let mut text = r;
        if !before.is_empty() {
            c.icon(
                before,
                rect(r.x + 16., r.y + (r.h - icon) / 2., icon, icon),
                2.,
                color,
            );
            text.x += gap;
            text.w -= gap;
        }
        if !after.is_empty() {
            c.icon(
                after,
                rect(r.x + r.w - 16. - icon, r.y + (r.h - icon) / 2., icon, icon),
                2.,
                color,
            );
            text.w -= gap;
        }
        Text { color, ..style }.put(c, label, text, Center);
    });
}

// The compositor translates a rasterized text group on a whole-pixel
// baseline. Include the parent offset when deciding which scanline owns a
// threshold crossing; subtract its snapped share before the parent moves.
fn stagger_plane(
    c: &mut Canvas,
    f: &Frame,
    index: usize,
    bounds: Rect,
    paint: impl FnOnce(&mut Canvas),
) {
    let layer = f.stagger(index);
    // The report header belongs to the paper. Sections inside the scroll
    // viewport have a separate raster origin and snap relative to it.
    let shift = if f.surface == Surface::LabRead && index > 0 {
        c.snap_delta_y(layer.y)
    } else {
        c.snap_delta_y(layer.y + f.content.y) - c.snap_delta_y(f.content.y)
    };
    c.save();
    // The header enters with the filtered paper. After the filter is
    // removed, the remaining short fade has its own snapped texture.
    let dx = if f.surface == Surface::LabRead
        && index == 0
        && layer.opacity > 0.
        && layer.opacity < 1.
    {
        if f.content.opacity == 1. && f.content.blur == 0. {
            c.snap(bounds).x - bounds.x
        } else {
            c.feedback
                .row_offset(0, c.physical(bounds).x, c.scale_factor(), true)
        }
    } else {
        0.
    };
    c.translate(dx, shift);
    // Glyphs use the nearest row. Keep the remainder on the artwork until
    // the entrance ends and the isolated child layer is no longer needed.
    let residual = if layer.opacity < 1. && matches!(f.surface, Surface::LabAlert | Surface::LabSum)
    {
        layer.y - shift + c.layer_remainder_y()
    } else {
        0.
    };
    c.set_graphic_offset_y(residual);
    if layer.opacity < 1. {
        c.isolate_fade(bounds);
    }
    c.group(bounds, layer.opacity, |c| {
        paint(c);
        // The summary header and footer span the full child layer.
        // Chips have a separate height that depends on wrapping.
        if residual != 0. && f.surface == Surface::LabSum && matches!(index, 0 | 3) {
            clip_layer_edges(c, bounds, residual);
        }
    });
    c.restore();
}

fn summary(c: &mut Canvas, s: &State, f: &Frame) {
    let z = scale(s);
    let w = f.width;
    let report = s.lab.report.as_ref();
    let head = Text::new(11., 15.4, 400, META, z).baseline(-1.);
    let body = Text::new(13., 18.2, 400, META, z).baseline(-1.);
    let head_h = head.line.max(20.);
    let title_top = 28. + head_h;
    stagger_plane(c, f, 0, rect(20., 16., w - 40., head_h), |c| {
        tile(c, rect(20., 16. + (head_h - 20.) / 2., 20., 20.), true);
        head.put(c, "检验科 LIS", rect(48., 16., w - 100., head_h), Left);
        head.baseline(0.)
            .put(c, "刚刚", rect(48., 16., w - 68., head_h), Right);
    });
    let mut y = title_top;
    // The title and metadata enter as one block. Keep their shared
    // fractional translation separate from each line's glyph baseline.
    stagger_plane(
        c,
        f,
        1,
        rect(20., title_top, w - 40., f.height - title_top),
        |c| {
            let title = report.map_or("检验报告", |r| string(&r["title"]));
            y = Text::new(17., 22.1, 600, WHITE, z).paragraph(c, title, 20., y, w - 40.) + 4.;
            if let Some(r) = report {
                y = body.paragraph(c, &meta(r, false), 20., y, w - 40.);
            }
        },
    );
    y += 12.;
    if let Some(r) = report {
        let area = rect(20., y, w - 40., f.height - y - 60.);
        stagger_plane(c, f, 2, area, |c| chips(c, r, area, z));
    } else if s.lab.loading {
        body.at(c, "正在校验报告对象与版本…", 20., y, w - 40.);
    } else if !s.lab.error.is_empty() {
        Text::new(12., 16.8, 400, ERROR, z).paragraph(c, s.lab.error, 20., y, w - 40.);
    }
    let h = (17.55 * z + 12.).max(32.);
    let y = f.height - 16. - h;
    stagger_plane(c, f, 3, rect(20., y, w - 40., h), |c| {
        let short = 32. + 26. * z;
        let long = 32. + 52. * z;
        button(c, rect(20., y, short, h), z, "稍后", Action::Escape, true);
        if s.lab.error.is_empty() {
            button(
                c,
                rect(w - 20. - long, y, long, h),
                z,
                "阅读报告",
                Action::Read,
                report.is_some() && !s.lab.loading,
            );
        } else {
            let x = (w + short - long) / 2.;
            button(
                c,
                rect(x - long / 2., y, long, h),
                z,
                "打开来源",
                Action::OpenSource,
                !s.stale() && s.route != "requesting",
            );
            button(
                c,
                rect(w - 20. - long, y, long, h),
                z,
                "重试读取",
                Action::Load,
                true,
            );
        }
    });
}

fn abnormal(item: &Value) -> bool {
    matches!(string(&item["flag"]), "H" | "L" | "A")
}
fn flag_color(item: &Value) -> Color {
    match string(&item["flag"]) {
        "H" | "A" => RED,
        "L" => BLUE,
        _ => WHITE,
    }
}
fn arrow(item: &Value) -> &'static str {
    match string(&item["flag"]) {
        "H" => "↑",
        "L" => "↓",
        _ => "",
    }
}
fn number(value: &Value) -> String {
    value.as_f64().map_or_else(|| "—".into(), |v| v.to_string())
}
fn result(item: &Value) -> String {
    item["text"]
        .as_str()
        .map_or_else(|| number(&item["value"]), str::to_owned)
}
fn numeric(item: &Value) -> Option<(f64, f64, f64)> {
    let (lo, hi, v) = (
        item["lo"].as_f64()?,
        item["hi"].as_f64()?,
        item["value"].as_f64()?,
    );
    (hi > lo).then_some((lo, hi, v))
}
fn deviation(item: &Value) -> f64 {
    numeric(item).map_or(0., |(lo, hi, v)| (lo - v).max(v - hi).max(0.) / (hi - lo))
}
fn range(item: &Value) -> Option<(f64, f64, f64)> {
    if !item["text"].is_null() {
        return None;
    }
    let (lo, hi, v) = numeric(item)?;
    let margin = (hi - lo) * 0.6;
    let min = if lo > 0. { lo - margin } else { 0. };
    let max = hi + margin;
    if max <= min || !(max - min).is_finite() {
        return None;
    }
    let p = |x: f64| ((x - min) / (max - min)).clamp(0.02, 0.98);
    Some((p(lo), p(hi) - p(lo), p(v)))
}
fn items(report: &Value) -> &[Value] {
    report["items"].as_array().map_or(&[], Vec::as_slice)
}

// Flex items and inline runs in the reference use the smallest 1/64 DIP
// advance wide enough for the shaped text. Take each independently, before
// placing the next chip or right-aligning the item value.
fn inline_width(style: Text, c: &mut Canvas, label: &str) -> f64 {
    (style.measure(c, label) * 64.).ceil() / 64.
}

fn chips(c: &mut Canvas, report: &Value, area: Rect, z: f64) {
    let mut bad: Vec<_> = items(report).iter().filter(|item| abnormal(item)).collect();
    if bad.len() > 3 {
        bad.sort_by(|x, y| deviation(y).total_cmp(&deviation(x)));
    }
    let left = Text::new(12., 16.8, 400, META, z);
    let mut x = area.x;
    let mut y = area.y;
    let h = left.line.max(28.);
    c.save();
    let residual = c.graphic_offset_y();
    let mut clip = c.snap(area);
    let scaled_height = c.physical(clip).h;
    if residual < 0. && scaled_height > 0. {
        // Reserve the partial leading scanline for the layer clip below.
        let pixel = clip.h / scaled_height;
        clip.y -= pixel;
        clip.h += pixel;
    }
    c.clip(clip);
    for (i, item) in bad.iter().take(4).enumerate() {
        let more = i == 3;
        let label = if more {
            format!("+{}", bad.len() - 3)
        } else {
            string(&item["abbr"]).into()
        };
        let mut value = if more { String::new() } else { result(item) };
        let color = if item["flag"] == "L" {
            0x409cffff
        } else {
            flag_color(item)
        };
        let right = Text {
            weight: 600,
            color,
            ..left
        };
        let dx = inline_width(left, c, &label);
        let mut w = dx + 16.;
        if !more {
            w += 4. + inline_width(right, c, &value);
            let mark = arrow(item);
            if !mark.is_empty() {
                w += inline_width(right, c, " ") + inline_width(right, c, mark);
                value.push(' ');
                value.push_str(mark);
            }
        }
        if x > area.x && x + w > area.x + area.w {
            x = area.x;
            y += h + 6.;
        }
        c.rect(c.snap(rect(x, y, w, h)), 14., FILL);
        left.put(c, &label, rect(x + 8., y, dx + 1., h), Left);
        right.put(c, &value, rect(x + 12. + dx, y, w - dx - 19., h), Left);
        x += w + 6.;
    }
    if residual != 0. && !bad.is_empty() {
        let height = (y + h - area.y).min(area.h);
        if height > 0. {
            clip_layer_edges(c, Rect { h: height, ..area }, residual);
        }
    }
    c.restore();
}

fn paper(c: &mut Canvas, s: &State, f: &Frame) {
    let z = scale(s);
    let w = f.width;
    let clearing = s.lab.stage == "burn";
    let visible = s
        .lab
        .report
        .as_ref()
        .filter(|_| !s.lab.privacy && !clearing);
    let text_w = w - 52. - 36. * z;
    let title = if s.lab.privacy {
        "检验报告已隐藏"
    } else {
        visible.map_or("本次快览已清除", |r| string(&r["title"]))
    };
    let mut y = 18.;
    stagger_plane(c, f, 0, rect(20., 18., text_w, f.height - 18.), |c| {
        y = Text::new(17., 22.1, 600, WHITE, z).paragraph(c, title, 20., y, text_w) + 4.;
        if let Some(r) = visible {
            y = Text::new(11., 15.95, 400, META, z).baseline(-1.).paragraph(
                c,
                &meta(r, true),
                20.,
                y,
                text_w,
            ) + 4.;
        } else if clearing && !s.lab.privacy {
            // Keep the clock and reader outline in place during the 50 ms
            // handoff. Never read or retain the cleared metadata.
            y += layout_px(15.95 * z) + 4.;
        }
        y = Text::new(11., 15.4, 400, GREEN, z).paragraph(
            c,
            "模拟报告　仅会话展示",
            20.,
            y,
            text_w,
        );
        y = y.max(18. + 36. * z);
    });
    let cy = (y + 18.) / 2.;
    let cx = w - 20. - 18. * z;
    let clock = rect(cx - 18. * z, cy - 18. * z, 36. * z, 36. * z);
    let offset = f.content.y + f.stagger(0).y;
    let residual = offset - c.snap_delta_y(offset);
    stagger_plane(c, f, 0, clock, |c| {
        let ms = s.lab.remaining.max(0.);
        let color = if ms <= 10000. { ORANGE } else { WHITE };
        let ratio = c.feedback.countdown(c.ink.now, (ms / 60000.).min(1.));
        c.progress(
            crate::icon_atlas::Ring::Countdown,
            clock,
            ratio,
            color,
            residual,
        );
        c.text(
            &(ms / 1000.).ceil().to_string(),
            clock,
            11. * z,
            600,
            WHITE,
            Center,
        );
    });
    let action_h = (17.55 * z + 12.).max(32.);
    let button_w = (53. + 52. * z).min((w - 44.) / 2.);
    let mut bottom = f.height - 16. - action_h;
    if !route(s).is_empty() {
        bottom -= 15.4 * z + 12.;
        Text::new(11., 15.4, 400, META, z).at(c, route(s), 16., bottom + action_h + 16., w - 32.);
    }
    let view = rect(0., y + 12., w, bottom - y - 26.);
    let enabled = !clearing;
    let elapsed = c.feedback.rows_elapsed(c.ink.now, visible.is_some());
    if s.lab.privacy {
        let bw = (60. + 104. * z).min(w - 32.);
        let reveal_h = action_h.max(34.);
        button(
            c,
            rect(
                (w - bw) / 2.,
                view.y + (view.h - reveal_h - 12.) / 2.,
                bw,
                reveal_h,
            ),
            z,
            "已隐藏，轻触查看",
            Action::Reveal,
            enabled,
        );
    } else if let Some(r) = visible {
        c.save();
        c.clip(c.snap(view));
        let start = view.y - c.ink.scroll;
        let rows_rect = rect(16., start, w - 32., view.h);
        let end = rows(c, r, rows_rect, z, Some((f, elapsed)), view);
        c.restore();
        scrollbar(c, view, end - start + 12., 0x5c5c60ff);
    } else if clearing {
        empty_sheet(c, view, z);
    }
    if visible.is_none() && s.lab.stage != "done" {
        reader_focus(c, view);
    }
    c.save();
    c.set_graphic_offset_y(c.layer_remainder_y());
    button(
        c,
        rect(16., bottom, button_w, action_h),
        z,
        "完整报告",
        Action::OpenSource,
        enabled
            && !s.stale()
            && s.route != "requesting"
            && (s.lab.report.is_some() || s.lab.privacy),
    );
    button(
        c,
        rect(w - 16. - button_w, bottom, button_w, action_h),
        z,
        "阅后即焚",
        Action::Burn,
        enabled,
    );
    c.restore();
}

fn reader_focus(c: &mut Canvas, view: Rect) {
    if !c.ink.keyboard || c.ink.focus.is_some() {
        return;
    }
    // CSS outline edges have square joins and snap independently at
    // fractional DPI. The parent body clip is already in effect.
    let outer = c.snap(inset(view, 1.));
    let inner = c.snap(inset(view, 3.));
    let lower = inner.y + inner.h;
    let right = inner.x + inner.w;
    // The text and card layers move in whole raster rows. Carry the
    // unsnapped remainder on the continuous outline before the parent
    // blur is applied. Its four edges must not overlap at the corners.
    let offset = c.layer_remainder_y();
    for edge in [
        rect(inner.x, outer.y + offset, inner.w, inner.y - outer.y),
        rect(inner.x, lower + offset, inner.w, outer.y + outer.h - lower),
        rect(outer.x, outer.y + offset, inner.x - outer.x, outer.h),
        rect(right, outer.y + offset, outer.x + outer.w - right, outer.h),
    ] {
        c.coverage_rect(edge, WHITE);
    }
}

fn done(c: &mut Canvas, s: &State, f: &Frame) {
    let z = scale(s);
    let label = "本次快览已清除";
    let w = Text::button(z).measure(c, label);
    let left = (f.width - w - 30.) / 2.;
    let y = (f.height - 22.) / 2.;
    let t = if f.reduced {
        1.
    } else {
        (f.content_ms - 200.) / 450.
    };
    c.feedback.active |= t < 1.;
    // The 30-unit dash reaches the end of both diagonal strokes before
    // its timeline ends. At that point rasterize the complete joined path.
    let d = 30. * cubic_bezier(t, 0.25, 0.1, 0.25, 1.) / 2f64.sqrt();
    if d >= 16. {
        c.icon("check", rect(left, y, 22., 22.), 2., GREEN);
    } else if t > 0. {
        // Lucide check: M20 6 9 17l-5-5. Animate the authored 30-unit dash.
        let mut svg = c.snap(rect(left, y, 22., 22.));
        // The animated SVG is composited independently of the hinted
        // label. Retain the fractional row through the last part of entry.
        svg.y += c.layer_remainder_y();
        c.check(svg, d, GREEN);
    }
    Text::button(z).put(c, label, rect(left + 30., 0., w + 1., f.height), Left);
}

// A blank, non-interactive sheet during the handoff to confirmation. Its layout
// depends only on the viewport and text zoom. No old row count, values,
// group boundaries, scroll position or pixels survive the reader epoch.
fn empty_sheet(c: &mut Canvas, view: Rect, z: f64) {
    c.save();
    c.clip(c.snap(view));
    let h = row_height(z, true);
    let mut y = view.y + 16. + layout_px(16.8 * z);
    while y < view.y + view.h {
        c.rect(c.snap(rect(view.x + 16., y, view.w - 32., h)), 16., CARD);
        y += h + 8.;
    }
    c.restore();
}

fn row_height(z: f64, bar: bool) -> f64 {
    24. + layout_px(20.3 * z) + layout_px(15.95 * z) + if bar { 14. } else { 0. }
}

pub(super) fn rows_height(report: &Value, z: f64) -> f64 {
    let values = items(report);
    let sections = [true, false]
        .into_iter()
        .filter(|&bad| values.iter().any(|v| abnormal(v) == bad))
        .count();
    (8. + layout_px(16.8 * z)) * sections as f64
        + values
            .iter()
            .map(|item| 8. + row_height(z, range(item).is_some()))
            .sum::<f64>()
}

pub(super) fn rows(
    c: &mut Canvas,
    report: &Value,
    area: Rect,
    z: f64,
    frame: Option<(&Frame, f64)>,
    view: Rect,
) -> f64 {
    let mut y = area.y;
    let mut index = 1;
    // Already settled rows are part of the normal flow below the focus
    // outline. Entering rows form their own composited layers above it.
    // Stagger indices are monotone, so there is at most one boundary.
    let mut pending_focus = frame.is_some();
    for bad in [true, false] {
        let group: Vec<_> = items(report)
            .iter()
            .filter(|i| abnormal(i) == bad)
            .collect();
        if group.is_empty() {
            continue;
        }
        if !bad {
            index += 1;
        }
        let heading = if bad {
            format!("异常 {} 项", group.len())
        } else {
            format!("其余 {} 项正常", group.len())
        };
        let style = Text::new(12., 16.8, 600, META, z).baseline(-0.5);
        let section = |c: &mut Canvas| style.at(c, &heading, area.x + 4., y + 8., area.w - 8.);
        if let Some((f, _)) = frame {
            if pending_focus && f.stagger(index).opacity < 1. {
                reader_focus(c, view);
                pending_focus = false;
            }
            stagger_plane(
                c,
                f,
                index,
                rect(area.x, y, area.w, 8. + style.line),
                section,
            );
        } else {
            section(c);
        }
        if bad {
            index += 1;
        }
        y += style.line + 8.;
        for item in group {
            index += 1;
            y += 8.;
            let bar = range(item);
            let h = row_height(z, bar.is_some());
            if y + h + 8. >= view.y && y < view.y + view.h {
                let r = rect(area.x, y, area.w, h);
                if let Some((f, elapsed)) = frame {
                    let i = index.min(11);
                    let t = if f.reduced {
                        1.
                    } else {
                        (elapsed - 350. - i as f64 * 50.) / 900.
                    };
                    c.feedback.active |= bar.is_some() && t < 1.;
                    let layer = f.stagger(i);
                    if pending_focus && layer.opacity < 1. {
                        reader_focus(c, view);
                        pending_focus = false;
                    }
                    if layer.opacity > 0. {
                        c.save();
                        let snapped_y = c.snap_delta_y(layer.y);
                        let dx = c.feedback.row_offset(
                            i,
                            c.physical(r).x,
                            c.scale_factor(),
                            layer.opacity < 1.,
                        );
                        c.translate(dx, snapped_y);
                        c.group(r, layer.opacity, |c| {
                            // Only an independently composited opaque card
                            // permits subpixel coverage. Once settled it
                            // returns to the reader's neutral text mask.
                            if layer.opacity < 1. {
                                c.lcd();
                            }
                            let residual = layer.y - snapped_y;
                            row(c, item, r, z, bar, feedback::ease_out(t), residual);
                            if layer.opacity < 1. && residual != 0. {
                                clip_layer_edges(c, r, residual);
                            }
                        });
                        c.restore();
                    }
                } else {
                    row(c, item, r, z, bar, 1., 0.);
                }
            }
            y += h;
        }
    }
    if pending_focus {
        reader_focus(c, view);
    }
    y
}

// A translated child has two independent edges from its rounded fill
// and composited layer. The paper mask samples the trailing edge
// again. Apply the extra coverage only to the two partial scanlines of
// the isolated layer. Glyph baselines and the hit rectangle stay put.
fn clip_layer_edges(c: &mut Canvas, bounds: Rect, residual: f64) {
    let mut snapped = c.snap(bounds);
    snapped.y += residual;
    let area = c.physical(snapped);
    let t = area.y - area.y.floor();
    let width = c.pixmap.width() as usize;
    let start = (area.x.round() as usize).min(width);
    let end = ((area.x + area.w).round() as usize).min(width);
    if t == 0. || end <= start {
        return;
    }
    for (row, coverage) in [
        (area.y.floor(), 1. - t),
        (area.y.floor() + area.h.round(), 1. - t * (1. - t)),
    ] {
        if !(0. ..f64::from(c.pixmap.height())).contains(&row) {
            continue;
        }
        let offset = row as usize * width;
        c.clip_band(4 * (offset + start)..4 * (offset + end), coverage);
    }
}

fn row(
    c: &mut Canvas,
    item: &Value,
    r: Rect,
    z: f64,
    bar: Option<(f64, f64, f64)>,
    progress: f64,
    residual_y: f64,
) {
    // A moving card's glyphs stay on their hinted baseline. Its background
    // and range graphic move continuously as a unit between raster rows.
    let graphic = |c: &Canvas, bounds| {
        let mut aligned = c.snap(bounds);
        aligned.y += residual_y;
        aligned
    };
    c.rect(graphic(c, r), 16., CARD);
    let x = r.x + 14.;
    let y = r.y + 12.;
    let w = r.w - 28.;
    let heading = Text::new(14., 20.3, 600, WHITE, z).baseline(-0.625);
    let sub = Text::new(11., 15.95, 400, META, z).baseline(-0.4375);
    let detail = Text { weight: 500, ..sub }.baseline(-0.5);
    let result_style = Text::new(18., 22.5, 600, WHITE, z).baseline(-0.5);
    let value = result(item);
    let unit = string(&item["unit"]);
    let mark = arrow(item);
    let value_width = inline_width(result_style, c, &value);
    let unit_width = if unit.is_empty() {
        0.
    } else {
        inline_width(detail, c, unit) + 3.
    };
    let mark_width = if mark.is_empty() {
        0.
    } else {
        inline_width(result_style, c, mark) + 4.
    };
    let total = value_width + unit_width + mark_width;
    let main_width = (w - total - 12.).max(0.);
    let value_x = x + w - total;
    // Align digits, superscript units and the optional arrow as one inline run.
    let center = y + (heading.line + sub.line) / 2. - 0.1875;
    let name = string(&item["name"]);
    let abbr = string(&item["abbr"]);
    let offset = inline_width(heading, c, name) + 6.;
    heading.at(c, name, x, y, main_width);
    detail.at(c, abbr, x + offset, y + 3. * z, main_width - offset);
    let reference = if !item["text"].is_null() {
        "来源定性结果".into()
    } else if item["lo"].is_null() && item["hi"].is_null() {
        "参考范围未提供".into()
    } else {
        format!("参考 {}–{}", number(&item["lo"]), number(&item["hi"]))
    };
    sub.at(c, &reference, x, y + heading.line, main_width);
    let color = flag_color(item);
    result_style.at(
        c,
        &value,
        value_x,
        center - result_style.line / 2.,
        value_width + 1.,
    );
    detail.at(
        c,
        unit,
        value_x + value_width + 3.,
        center - 5. * z,
        unit_width,
    );
    Text {
        color,
        ..result_style
    }
    .at(
        c,
        mark,
        x + w - mark_width + 4.,
        center - result_style.line / 2.,
        mark_width,
    );
    if let Some((low, span, dot)) = bar {
        let y = r.y + r.h - 16.;
        c.rect(graphic(c, rect(x, y, w, 4.)), 2., 0xffffff1f);
        c.rect(
            // Percentage inset and width are separate layout units. Snapping
            // their unquantized sum can move the right edge by one pixel.
            graphic(c, rect(x + layout_px(w * low), y, layout_px(w * span), 4.)),
            2.,
            0xffffff42,
        );
        let center = graphic(c, rect(x + w * dot * progress, y + 2., 1., 1.));
        c.circle(center.x, center.y, 8., CARD);
        c.circle(center.x, center.y, 5., color);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        draw::Ink,
        motion::{Layout, Motion},
    };
    use serde_json::json;

    #[test]
    fn card_layer_coverage_is_premultiplied_and_clipped_to_its_extent() {
        let mut c = Canvas::new(
            tiny_skia::Pixmap::new(30, 20).unwrap(),
            1.,
            Ink::default(),
            Feedback::default(),
        );
        c.pixmap.fill(tiny_skia::Color::from_rgba8(28, 28, 30, 255));
        clip_layer_edges(&mut c, rect(5., 2., 20., 11.), 0.5);
        for (x, y, red, alpha) in [
            (5, 2, 14, 128),
            (24, 13, 21, 191),
            (4, 2, 28, 255),
            (25, 13, 28, 255),
            (6, 6, 28, 255),
        ] {
            let p = c.pixmap.pixel(x, y).unwrap();
            assert_eq!((p.red(), p.alpha()), (red, alpha));
        }
        clip_layer_edges(&mut c, rect(-5., -2., 42., 19.), -0.25);
        assert_eq!(c.pixmap.pixel(0, 0).unwrap().red(), 28);
        assert!(c.pixmap.pixels().iter().all(|p| p.blue() <= p.alpha()));
    }

    #[test]
    fn scroll_sections_snap_in_their_own_layer_while_the_header_uses_the_parent() {
        let mut c = Canvas::new(
            tiny_skia::Pixmap::new(120, 90).unwrap(),
            1.,
            Ink::default(),
            Feedback::default(),
        );
        let mut motion = Motion::default();
        motion.update(Layout::default(), 0.);
        let open = Layout {
            surface: Surface::LabRead,
            ..Default::default()
        };
        let mut frame = (0..48)
            .map(|i| motion.update(open, f64::from(i) * 16.))
            .find(|f| f.surface == Surface::LabRead && (f.content.y - 0.216).abs() < 0.0001)
            .expect("reader reaches the fractional entry offset");
        let b = rect(10., 20., 96., 20.);
        stagger_plane(&mut c, &frame, 1, b, |c| c.hit(b, Action::Read));
        assert_eq!(c.hits[0].0.y, 21.);
        frame.surface = Surface::LabSum;
        stagger_plane(&mut c, &frame, 1, b, |c| c.hit(b, Action::Read));
        assert_eq!(c.hits[1].0.y, 22.);
    }

    #[test]
    fn moving_card_retains_glyph_baselines_and_subpixel_graphics() {
        let _session = crate::typeface::initialize().unwrap();
        let render = |dy| {
            let mut c = Canvas::new(
                tiny_skia::Pixmap::new(320, 90).unwrap(),
                1.,
                Ink::default(),
                Feedback::default(),
            );
            let item = json!({"name":"合成","abbr":"A","value":1,"lo":0,"hi":2,"flag":"N"});
            row(
                &mut c,
                &item,
                rect(0., 4., 320., 74.),
                1.,
                Some((0.2, 0.5, 0.4)),
                1.,
                dy,
            );
            c.pixmap
        };
        let fixed = render(0.);
        let moving = render(0.25);
        assert_eq!(fixed.pixel(80, 4).unwrap().alpha(), 255);
        assert_eq!(moving.pixel(80, 4).unwrap().alpha(), 191);
        assert_ne!(moving.pixel(32, 62), fixed.pixel(32, 62));
        for y in 18..46 {
            for x in 14..300 {
                assert_eq!(moving.pixel(x, y), fixed.pixel(x, y));
            }
        }
    }

    #[test]
    fn focus_outline_keeps_the_fractional_scroll_layer_offset_without_doubled_corners() {
        let mut c = Canvas::new(
            tiny_skia::Pixmap::new(24, 24).unwrap(),
            1.,
            Ink {
                keyboard: true,
                ..Default::default()
            },
            Feedback::default(),
        );
        let view = rect(0., 0., 24., 24.);
        c.layer(
            crate::motion::Layer {
                y: 1.25,
                ..Default::default()
            },
            view,
            crate::draw::LayerContent::Grouped,
            |c| reader_focus(c, view),
        );
        assert_eq!(c.layer_remainder_y(), 0.);
        let at = |x, y| c.pixmap.pixel(x, y).unwrap().alpha();
        assert_eq!([at(12, 2), at(12, 3), at(12, 4)], [191, 255, 64]);
        assert_eq!(at(1, 2), at(12, 2));
        assert_eq!(at(1, 4), 255);
        assert_eq!(at(12, 5), 0);
    }

    #[test]
    fn disposal_has_only_inert_blank_cards_within_the_viewport() {
        let mut c = Canvas::new(
            tiny_skia::Pixmap::new(200, 220).unwrap(),
            1.,
            Ink {
                scroll: 76.,
                ..Default::default()
            },
            Feedback::default(),
        );
        empty_sheet(&mut c, rect(0., 12., 200., 150.), 1.);
        assert!(c.hits.is_empty() && !c.feedback.active);
        assert_eq!(c.pixmap.pixel(100, 45).unwrap().red(), 28);
        assert_eq!(c.pixmap.pixel(100, 161).unwrap().red(), 28);
        assert_eq!(c.pixmap.pixel(100, 162).unwrap().alpha(), 0);
        assert_eq!(c.pixmap.pixel(100, 42).unwrap().alpha(), 0);
    }

    #[test]
    fn group_offset_snaps_once_at_the_composed_baseline() {
        let mut motion = Motion::default();
        let open = Layout {
            surface: Surface::LabSum,
            ..Layout::default()
        };
        motion.update(Layout::default(), 0.);
        let mut frame = motion.update(open, 0.);
        for n in 1..=22 {
            frame = motion.update(open, f64::from(n) * 16.);
        }
        let parent = frame.content.y;
        let child = frame.stagger(0).y;
        assert!(parent < 0.5 && child < 0.5 && parent + child > 0.5);
        let mut c = Canvas::new(
            tiny_skia::Pixmap::new(80, 64).unwrap(),
            1.,
            Ink::default(),
            Feedback::default(),
        );
        let button = rect(10., 12., 50., 32.);
        stagger_plane(&mut c, &frame, 0, button, |c| c.hit(button, Action::Read));
        assert_eq!(c.hits[0].0.y, button.y + 1.);
    }

    #[test]
    fn entering_card_covers_focus_until_its_stagger_ends() {
        let report = json!({"items":[{"name":"合成","abbr":"X","flag":"N","value":1}]});
        let view = rect(0., 0., 200., 76.);
        let card_area = rect(16., 0., 168., 76.);
        let render = |frame: &Frame| {
            let mut c = Canvas::new(
                tiny_skia::Pixmap::new(200, 76).unwrap(),
                1.,
                Ink {
                    keyboard: true,
                    ..Default::default()
                },
                Feedback::default(),
            );
            rows(&mut c, &report, card_area, 1., Some((frame, 0.)), view);
            c.pixmap.pixel(120, 73).unwrap().red()
        };
        let mut motion = Motion::default();
        let open = Layout {
            surface: Surface::LabRead,
            ..Layout::default()
        };
        motion.update(Layout::default(), 0.);
        let mut frame = motion.update(open, 0.);
        for n in 1..=20 {
            frame = motion.update(open, f64::from(n) * 16.);
        }
        assert_eq!(frame.surface, Surface::LabRead);
        let opacity = frame.stagger(3).opacity;
        assert!(opacity > 0. && opacity < 1.);
        let expected = (255. - (255. - 28.) * opacity).round() as u8;
        assert!(render(&frame).abs_diff(expected) <= 1);
        for n in 21..=70 {
            frame = motion.update(open, f64::from(n) * 16.);
        }
        assert_eq!(render(&frame), 255);
    }

    #[test]
    fn range_requires_valid_numeric_bounds() {
        for item in [
            json!({"lo":0,"hi":2,"value":1,"text":"定性"}),
            json!({"lo":null,"hi":2,"value":1}),
            json!({"lo":2,"hi":2,"value":1}),
            json!({"lo":2,"hi":1,"value":1}),
        ] {
            assert!(range(&item).is_none());
        }
    }

    #[test]
    fn range_clamps_dot_but_preserves_source_flag() {
        let item = json!({"lo":0,"hi":6,"value":18.4,"flag":"N"});
        let (start, _, dot) = range(&item).unwrap();
        assert_eq!((start, dot), (0.02, 0.98));
        assert!(!abnormal(&item));
    }
}
