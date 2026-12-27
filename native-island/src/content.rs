//! Clinical content in logical pixels. The shell and the fixed-size content use
//! different coordinate spaces while a spring is moving.
use crate::{
    draw::{Align, Canvas, Color, Rect},
    motion::{Frame, Surface},
    state::{Action, State},
};
use serde_json::Value;
use Align::{Center, Left, Right};

mod feedback;
mod island;
mod lab;
mod panels;
mod source;

pub use feedback::Feedback;
pub use source::source;

const WHITE: Color = 0xffffffff;
const BLACK: Color = 0x000000ff;
const SECONDARY: Color = 0xebebf599;
const CARD: Color = 0x1c1c1eff;
const FILL: Color = 0xffffff24;
const HOVER: Color = 0xffffff33;
const GREEN: Color = 0x30d158ff;
const RED: Color = 0xff453aff;
const BLUE: Color = 0x0a84ffff;
const YELLOW: Color = 0xffd60aff;
const ORANGE: Color = 0xff9f0aff;
const SEPARATOR: Color = 0x545458a6;

fn rect(x: f64, y: f64, w: f64, h: f64) -> Rect {
    Rect::new(x, y, w.max(0.), h.max(0.))
}

fn centered(r: Rect, size: f64) -> Rect {
    rect(r.x + (r.w - size) / 2., r.y + (r.h - size) / 2., size, size)
}

fn inset(r: Rect, pad: f64) -> Rect {
    rect(r.x + pad, r.y + pad, r.w - 2. * pad, r.h - 2. * pad)
}

// Blink accumulates line boxes in 1/64 DIP units. Delaying that conversion
// until pixel snapping moves later rows by a pixel on long reports.
fn layout_px(value: f64) -> f64 {
    (value * 64.).floor() / 64.
}

#[derive(Clone, Copy)]
struct Text {
    size: f64,
    line: f64,
    weight: u16,
    color: Color,
    tracking: f64,
    optical_y: f64,
}

impl Text {
    fn new(size: f64, line: f64, weight: u16, color: Color, z: f64) -> Self {
        Self {
            size: size * z,
            line: layout_px(line * z),
            weight,
            color,
            tracking: 0.,
            optical_y: 0.,
        }
    }
    /// Correct DirectWrite's centered run to the original CSS line baseline.
    /// The correction is in DIP and never changes the line box or hit target.
    fn baseline(self, dy: f64) -> Self {
        Self {
            optical_y: dy,
            ..self
        }
    }
    fn spaced(self, tracking: f64) -> Self {
        Self { tracking, ..self }
    }
    fn body(z: f64) -> Self {
        Self::new(13., 18., 400, SECONDARY, z)
    }
    fn caption(z: f64) -> Self {
        Self::new(11., 14., 500, SECONDARY, z).spaced(0.1)
    }
    fn button(z: f64) -> Self {
        Self::new(13., 18., 600, WHITE, z)
    }

    fn face(self, s: &str) -> u16 {
        // Chrome maps medium to Segoe UI Variable Text Semibold for Latin
        // captions and to Microsoft YaHei UI Regular for Chinese captions.
        if self.weight == 500 && s.chars().all(|c| c.is_ascii() || c == '·') {
            600
        } else {
            self.weight
        }
    }
    fn measure(self, c: &mut Canvas, s: &str) -> f64 {
        if self.tracking == 0. {
            c.measure(s, self.size, self.face(s))
        } else {
            c.measure_tracked(s, self.size, self.face(s), self.tracking)
        }
    }
    fn put(self, c: &mut Canvas, s: &str, mut r: Rect, align: Align) {
        if r.w > 0. && r.h > 0. && !s.is_empty() {
            r.y += self.optical_y;
            if self.tracking == 0. {
                c.text(s, r, self.size, self.face(s), self.color, align);
            } else {
                c.tracked_text(
                    s,
                    r,
                    self.size,
                    self.face(s),
                    self.color,
                    align,
                    self.tracking,
                );
            }
        }
    }
    fn at(self, c: &mut Canvas, s: &str, x: f64, y: f64, w: f64) {
        self.put(c, s, rect(x, y, w, self.line), Left)
    }
    fn elide(self, c: &mut Canvas, s: &str, r: Rect) {
        if r.w <= 0. {
            return;
        }
        // Overflow-hidden text still clips overhanging ink when it fits.
        c.save();
        c.clip_text(r);
        if s.chars().count() as f64 * self.size <= r.w || self.measure(c, s) <= r.w {
            self.put(c, s, r, Left);
        } else {
            let room = r.w - self.measure(c, "…");
            let ends: Vec<_> = s.char_indices().map(|(i, _)| i).collect();
            let fit = ends.partition_point(|&end| self.measure(c, &s[..end]) <= room);
            let end = ends.get(fit.saturating_sub(1)).copied().unwrap_or(0);
            self.put(c, &format!("{}…", s[..end].trim_end()), r, Left);
        }
        c.restore();
    }

    /// Keep full-width punctuation next to the preceding glyph when wrapping CJK.
    fn lines<'a>(self, c: &mut Canvas, s: &'a str, width: f64) -> Vec<&'a str> {
        if width <= 0. {
            return Vec::new();
        }
        let mut lines = Vec::new();
        let mut rest = s.trim();
        while !rest.is_empty() {
            let mut fit = 0;
            // Measure complete runs to retain proportional Latin shaping.
            let ends: Vec<_> = rest
                .char_indices()
                .take(128)
                .map(|(i, ch)| i + ch.len_utf8())
                .collect();
            let mut hi = ends.len();
            while fit < hi {
                let mid = (fit + hi) / 2;
                if self.measure(c, &rest[..ends[mid]]) <= width + 0.01 {
                    fit = mid + 1;
                } else {
                    hi = mid;
                }
            }
            let mut n = ends[fit.saturating_sub(1)];
            if let Some(newline) = rest[..n].find('\n') {
                n = newline;
            } else if fit > 1
                && rest[n..].starts_with(['，', '。', '、', '！', '：', '；', '？', '）'])
            {
                n = ends[fit - 2];
            } else if rest[n..].starts_with(|ch: char| ch.is_ascii_alphanumeric()) {
                if let Some(i) = rest[..n].rfind(|ch: char| !ch.is_ascii_alphanumeric()) {
                    n = i + rest[i..].chars().next().map_or(0, char::len_utf8);
                }
            }
            lines.push(rest[..n].trim_end());
            rest = rest[n..].trim_start();
        }
        lines
    }

    fn paragraph(self, c: &mut Canvas, s: &str, x: f64, y: f64, w: f64) -> f64 {
        let mut top = y;
        for line in self.lines(c, s, w) {
            self.at(c, line, x, top, w);
            top += self.line;
        }
        top
    }
}

fn string(v: &Value) -> &str {
    v.as_str().unwrap_or_default()
}
fn timer_selected(s: &State) -> bool {
    s.selected.as_deref() == Some("timer") || s.primary().is_none()
}
fn scale(s: &State) -> f64 {
    s.settings["textScale"].as_f64().unwrap_or(1.)
}
fn accent(s: &State) -> Color {
    if s.unavailable() {
        return 0x8e8e93ff;
    }
    if timer_selected(s) {
        return ORANGE;
    }
    match s.primary().and_then(|p| p["tone"].as_str()) {
        Some("error") => RED,
        Some("warning") => YELLOW,
        Some("success") => GREEN,
        _ => BLUE,
    }
}

fn scenario(a: &Value) -> &'static str {
    match string(&a["scenario"]) {
        "S02" => "heart-pulse",
        "S03" => "flask-conical",
        "S04" => "file-heart",
        "S05" => "wallet",
        "S06" => "clipboard-list",
        "S07" => "phone-forwarded",
        "S08" => "file-warning",
        "S09" => "test-tube-diagonal",
        "S10" => "droplets",
        "S11" => "pill",
        "S12" => "scan-line",
        "S13" => "truck",
        "S14" => "messages-square",
        "S15" => "stethoscope",
        _ => "activity",
    }
}
fn excerpt(s: &str, n: usize) -> String {
    let s = s.trim_end_matches(['。', '！', '!', '；', ';']);
    match s.char_indices().nth(n) {
        Some((i, _)) => format!("{}…", &s[..i]),
        None => s.to_owned(),
    }
}
fn stamp(at: &Value) -> String {
    use windows_sys::Win32::{
        Foundation::{FILETIME, SYSTEMTIME},
        System::Time::{FileTimeToSystemTime, SystemTimeToTzSpecificLocalTime},
    };
    const MISSING: &str = "来源时间未提供";
    let Some(ms) = at.as_f64() else {
        return MISSING.into();
    };
    let ticks = ((ms + 11644473600000.) * 10000.) as u64;
    let file = FILETIME {
        dwLowDateTime: ticks as u32,
        dwHighDateTime: (ticks >> 32) as u32,
    };
    let mut utc = SYSTEMTIME::default();
    let mut local = SYSTEMTIME::default();
    // SAFETY: Both calls use live stack values. A null zone selects the OS setting.
    if unsafe {
        FileTimeToSystemTime(&file, &mut utc) != 0
            && SystemTimeToTzSpecificLocalTime(std::ptr::null(), &utc, &mut local) != 0
    } {
        format!("{:02}:{:02}", local.wHour, local.wMinute)
    } else {
        MISSING.into()
    }
}
fn timer_text(ms: f64) -> String {
    let seconds = (ms / 1000.).ceil().max(0.) as u64;
    format!("{:02}:{:02}", seconds / 60, seconds % 60)
}
fn privacy(s: &State) -> &'static str {
    if s.settings["role"] == "none" {
        "请在工作空间登录"
    } else if s.settings["privacy"] == true {
        "隐私保护已开启"
    } else {
        "当前岗位没有查看权限"
    }
}
fn route(s: &State) -> &'static str {
    match s.route {
        "failed" => "未能打开来源，请重试",
        "mismatch" => "对象或版本不匹配，已阻止打开",
        "unauthorized" => "授权已变化，请重新登录",
        "requesting" => "正在校验对象与版本",
        "requested" => "已请求打开来源，不代表已接收",
        "opened" => "已打开模拟来源，未提交临床确认",
        _ => "",
    }
}

fn stagger(c: &mut Canvas, f: &Frame, index: usize, paint: impl FnOnce(&mut Canvas)) {
    let layer = f.stagger(index);
    c.save();
    c.translate(0., layer.y);
    c.alpha(layer.opacity);
    paint(c);
    c.restore();
}

enum Group {
    WithText,
    Artwork,
}

// The browser composites a card with its contents before fading the group.
// Do not fade the label over an already translucent card.
fn stagger_group(
    c: &mut Canvas,
    f: &Frame,
    index: usize,
    bounds: Rect,
    content: Group,
    paint: impl FnOnce(&mut Canvas),
) {
    let layer = f.stagger(index);
    c.save();
    match content {
        Group::WithText => {
            c.translate(0., layer.y);
            c.group(bounds, layer.opacity, paint);
        }
        Group::Artwork => {
            let entering_paper = f.surface.lab() && layer.opacity < 1.;
            let extra = if entering_paper {
                c.layer_remainder_y()
            } else {
                0.
            };
            c.translate(0., layer.y + extra);
            if entering_paper {
                c.isolate_fade(bounds);
            }
            c.graphic_group(bounds, layer.opacity, paint);
        }
    }
    c.restore();
}

fn control(
    c: &mut Canvas,
    r: Rect,
    action: Action,
    enabled: bool,
    radius: f64,
    fill: Color,
    paint: impl FnOnce(&mut Canvas),
) {
    let focused = enabled && c.ink.focus.as_ref() == Some(&action);
    let amount = c.feedback.press_scale(&action);
    let (bg, opacity) = c.feedback.button(&c.ink, &action, enabled, fill);
    if enabled {
        c.hit(r, action);
    }
    c.group(r, opacity, |c| {
        if bg != 0 {
            // Resolve the CSS border box before compressing the fill.
            // The unscaled hit rectangle remains the layout rectangle.
            let r = c.aligned_box(r);
            let pad_x = r.w * (1. - amount) / 2.;
            let pad_y = r.h * (1. - amount) / 2.;
            c.rect(
                rect(r.x + pad_x, r.y + pad_y, r.w * amount, r.h * amount),
                radius * amount,
                bg,
            );
        }
        paint(c);
        if focused {
            c.stroke(inset(r, 2.), (radius - 2.).max(1.), 2., 0xffffffcc);
        }
    });
}

fn close(c: &mut Canvas, r: Rect, action: Action) {
    let fill = if c.ink.hover.as_ref() == Some(&action) {
        HOVER
    } else {
        FILL
    };
    let size = 24. * c.feedback.press_scale(&action);
    control(c, r, action, true, 16., 0, |c| {
        let parent = c.aligned_box(r);
        c.circle(
            parent.x + parent.w / 2.,
            parent.y + parent.h / 2.,
            size / 2.,
            fill,
        );
        c.icon("x", centered(r, 12.), 1.75, WHITE);
    });
}

fn source_button(c: &mut Canvas, s: &State, x_right: f64, cy: f64, max: f64) -> f64 {
    let z = scale(s);
    let loading = s.route == "requesting";
    let label = if loading {
        "正在校验"
    } else {
        s.primary().map_or("", |a| string(&a["actionLabel"]))
    };
    let style = Text::new(13., 18., 600, BLACK, z);
    let w = (style.measure(c, label) + 50.).max(64.).min(max);
    let h = (style.line + 12.).max(32.);
    let x = x_right - w;
    let r = rect(x, cy - h / 2., w, h);
    let shift = c.feedback.shake;
    c.save();
    c.translate(shift, 0.);
    control(
        c,
        r,
        Action::OpenSource,
        !s.stale() && !loading,
        16.,
        accent(s),
        |c| {
            if c.feedback.shaking {
                c.lcd();
            }
            style.put(c, label, rect(x + 14., r.y, w - 50., h), Center);
            c.icon(
                "arrow-up-right",
                rect(x_right - 30., cy - 8., 16., 16.),
                1.75,
                BLACK,
            );
        },
    );
    c.restore();
    x
}

fn scrollbar(c: &mut Canvas, view: Rect, content_height: f64, color: Color) {
    let max = (content_height - view.h).max(0.);
    c.feedback.scroll_max = max;
    if max > 0. && view.h > 16. && c.ink.scroll > 0. {
        let thumb = (view.h * view.h / content_height).max(16.);
        let y = view.y + (view.h - thumb) * (c.ink.scroll / max).clamp(0., 1.);
        c.rect(rect(view.x + view.w - 4., y, 4., thumb), 2., color);
    }
}

/// Only the personal clock and an anonymous activity glyph/count can
/// leave the island. No labels, source identifiers or reports are rendered.
pub(crate) fn pill(c: &mut Canvas, s: &State, f: &Frame, r: Rect, clock: bool) {
    let mut frame = *f;
    frame.surface = Surface::Compact;
    c.feedback.begin(&c.ink, s, &frame);
    let cy = r.y + r.h * 0.5;
    if clock {
        let size = 13. * scale(s);
        let time = timer_text(s.timer.remaining);
        let width = feedback::digits_width(c, &time, size);
        let show_icon = r.w >= width + 32.;
        let prefix = if show_icon { 22. } else { 0. };
        let x = r.x + (r.w - width - prefix) * 0.5;
        let name = if s.timer.status == "paused" {
            "pause"
        } else {
            "timer"
        };
        if show_icon || r.w < width + 6. {
            let left = if show_icon { x } else { r.x + (r.w - 16.) / 2. };
            c.icon(name, rect(left, cy - 8., 16., 16.), 1.75, ORANGE);
        }
        if r.w < width + 6. {
            return;
        }
        c.save();
        c.clock_figures();
        feedback::digits(c, &time, x + prefix, cy - 0.59 * size, size);
        c.restore();
    } else if s.items.len() > 2 {
        c.text(
            &(s.items.len() - 1).to_string(),
            r,
            13. * scale(s),
            600,
            WHITE,
            Center,
        );
    } else {
        c.icon("activity", centered(r, 16.), 1.75, WHITE);
    }
}

pub fn paint(c: &mut Canvas, s: &State, f: &Frame) {
    c.feedback.begin(&c.ink, s, f);
    match f.surface {
        Surface::Idle => {
            let undo = s.undo() && !s.blocked();
            let r = rect(0., 0., f.width, f.height);
            control(
                c,
                r,
                if undo { Action::Undo } else { Action::Expand },
                true,
                0.,
                0,
                |c| {
                    if undo {
                        Text::button(scale(s)).put(c, "撤销", r, Center);
                    }
                },
            );
        }
        Surface::Compact => island::compact(c, s, f),
        Surface::Alert => island::alert(c, s, f),
        Surface::Rich => island::rich(c, s, f),
        Surface::Stack => {
            panels::stack(c, s, f);
            if c.ink.menu && s.panel == "settings" {
                panels::picker(c, s, f);
            }
        }
        Surface::LabAlert | Surface::LabSum | Surface::LabRead | Surface::LabDone => {
            lab::paint(c, s, f)
        }
    }
    if s.overflow > 0 && s.view == "expanded" {
        let r = rect(16., f.height - 18., f.width - 32., 14.);
        c.rect(r, 0., BLACK);
        Text::caption(1.).put(
            c,
            &format!("超出容量 {} 项，请回工作空间查看", s.overflow),
            r,
            Left,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        draw::Ink,
        motion::{Layout, Motion},
    };

    #[test]
    fn ellipsis_clips_glyph_overhang_even_for_a_short_title() {
        let _session = crate::typeface::initialize().unwrap();
        let mut c = Canvas::new(
            tiny_skia::Pixmap::new(82, 40).unwrap(),
            1.,
            Ink::default(),
            Feedback::default(),
        );
        let label = Text::new(17., 22., 600, WHITE, 1.)
            .spaced(-0.3)
            .baseline(1.);
        label.elide(&mut c, "病危", rect(10., 5., 60., 22.));
        assert!(c.pixmap.pixels().iter().any(|p| p.alpha() > 0));
        for y in 0..40 {
            assert_eq!(c.pixmap.pixel(9, y).unwrap().alpha(), 0);
        }
        label.put(&mut c, "A", rect(0., 5., 16., 22.), Left);
        assert!((0..40).any(|y| (0..9).any(|x| c.pixmap.pixel(x, y).unwrap().alpha() > 0)));
    }

    fn render(s: &State, surface: Surface, ink: Ink) -> Canvas {
        let mut canvas = Canvas::new(
            tiny_skia::Pixmap::new(560, 580).unwrap(),
            1.,
            ink,
            Feedback::default(),
        );
        let mut motion = Motion::default();
        let frame = motion.update(
            Layout {
                surface,
                available: 800.,
                height: 900.,
                canvas_width: 560.,
                reduced: s.reduced,
                ..Default::default()
            },
            0.,
        );
        paint(&mut canvas, s, &frame);
        canvas
    }

    #[test]
    fn empty_hover_has_no_decorative_pixels_or_frames() {
        let mut state = State::default();
        state.action(Action::Hover(true));
        let canvas = render(
            &state,
            Surface::Idle,
            Ink {
                hover: Some(Action::Expand),
                ..Default::default()
            },
        );
        assert!(!canvas.feedback.active);
        assert!(canvas.pixmap.data().iter().all(|b| *b == 0));
        assert_eq!(canvas.hits.len(), 1);
        assert_eq!(canvas.hits[0].1, Action::Expand);
    }

    #[test]
    fn unavailable_reader_never_paints_a_stale_snapshot_or_its_actions() {
        let mut state = State::default();
        state.lab.stage = "read";
        state.lab.report = Some(serde_json::json!({"title":"合成报告","items":[]}));
        let canvas = render(&state, Surface::LabRead, Ink::default());
        assert!(canvas.hits.is_empty());
        assert!(canvas.pixmap.data().iter().all(|b| *b == 0));
    }

    #[test]
    fn timer_controls_have_separate_targets_and_skip_disabled_end() {
        let mut state = State::default();
        state.action(Action::Expand);
        let canvas = render(&state, Surface::Rich, Ink::default());
        assert!(canvas
            .hits
            .iter()
            .any(|(r, a)| r.contains(274., 128.) && *a == Action::Personal("start")));
        assert!(!canvas
            .hits
            .iter()
            .any(|(_, a)| *a == Action::Personal("end")));
        state.action(Action::Personal("start"));
        let running = render(&state, Surface::Rich, Ink::default());
        assert!(running
            .hits
            .iter()
            .any(|(r, a)| r.contains(330., 128.) && *a == Action::Personal("end")));
    }

    #[test]
    fn settings_scroll_clips_invisible_buttons() {
        let mut state = State::default();
        state.action(Action::Settings);
        let top = render(&state, Surface::Stack, Ink::default());
        assert!(top.feedback.scroll_max > 0.);
        assert!(!top.hits.iter().any(|(_, a)| matches!(a, Action::Quiet(_))));
        let bottom = render(
            &state,
            Surface::Stack,
            Ink {
                scroll: top.feedback.scroll_max,
                ..Default::default()
            },
        );
        assert!(bottom
            .hits
            .iter()
            .any(|(_, a)| matches!(a, Action::Quiet(0))));
        assert!(!bottom
            .hits
            .iter()
            .any(|(_, a)| *a == Action::Toggle("dock")));
    }

    #[test]
    fn countdown_rounds_up_like_the_rendered_timer() {
        assert_eq!(timer_text(1500000.), "25:00");
        assert_eq!(timer_text(59001.), "01:00");
        assert_eq!(timer_text(0.), "00:00");
    }

    #[test]
    fn excerpts_do_not_split_utf8_or_keep_final_punctuation() {
        assert_eq!(excerpt("协作🙂动态。", 3), "协作🙂…");
        assert_eq!(excerpt("合成场景！", 4), "合成场景");
    }
}
