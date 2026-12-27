//! Finite effects scoped to the mounted content. No activity or report text
//! is cached: the only glyph history is the numeric timer/count.
use super::*;
use crate::draw::Ink;
use crate::icon_atlas::IconPhase;
use crate::motion::{cubic_bezier, Spring};
use std::{
    collections::{hash_map::DefaultHasher, HashMap},
    hash::{Hash, Hasher},
};

#[derive(Clone, Copy, PartialEq)]
struct Button {
    fill: Color,
    opacity: f64,
}

impl Button {
    fn blend(self, to: Self, p: f64) -> Self {
        if p >= 1. || self == to {
            return to;
        }
        if p <= 0. {
            return self;
        }
        let (left, right) = (self.fill.to_be_bytes(), to.fill.to_be_bytes());
        let a = (1. - p) * left[3] as f64;
        let b = p * right[3] as f64;
        let mut channels = [0u8; 4];
        if a + b > 0. {
            for i in 0..3 {
                channels[i] = ((a * left[i] as f64 + b * right[i] as f64) / (a + b)).round() as u8;
            }
            channels[3] = (a + b).round() as u8;
        }
        Self {
            fill: Color::from_be_bytes(channels),
            opacity: self.opacity + (to.opacity - self.opacity) * p,
        }
    }
}

struct Transition {
    from: Button,
    to: Button,
    since: f64,
    seen: bool,
}

fn key(action: &Action) -> u64 {
    // Keep a small presentation key, never a copy of a source identity.
    let mut hash = DefaultHasher::new();
    std::mem::discriminant(action).hash(&mut hash);
    match action {
        Action::Choose(id) => id.hash(&mut hash),
        Action::Toggle(setting) => setting.hash(&mut hash),
        Action::Quiet(ms) => ms.hash(&mut hash),
        Action::Personal("end") => "end".hash(&mut hash),
        _ => {}
    }
    hash.finish()
}

#[derive(Default)]
struct Slots {
    current: String,
    previous: String,
    changed: f64,
    advance: Option<(f64, Advance)>,
    origin: Option<(f64, f64)>,
}

#[derive(Default)]
struct Countdown {
    from: f64,
    target: f64,
    changed: f64,
}

impl Countdown {
    fn value(&self, now: f64) -> f64 {
        self.from + (self.target - self.from) * ((now - self.changed) / 100.).clamp(0., 1.)
    }
}

impl Slots {
    fn progress(&mut self, value: &str, now: f64, reduced: bool) -> f64 {
        if self.current != value {
            self.previous = std::mem::replace(&mut self.current, value.to_owned());
            self.changed = now;
            self.origin = None;
        }
        let p = (now - self.changed) / 200.;
        if reduced || self.previous.is_empty() || p >= 1. {
            self.previous.clear();
            self.origin = None;
            return 1.;
        }
        ease_out(p)
    }

    // A rolling digit is rasterized once. Its layer translates in whole
    // device pixels until the animation is released, even when a spring
    // settles onto a slightly different 1/64-DIP layout in the meantime.
    fn roll_offset(&mut self, x: f64, scale: f64) -> f64 {
        if self.previous.is_empty() {
            return 0.;
        }
        layer_offset(&mut self.origin, x, scale)
    }
}

// A rasterized layer follows integral device pixels while its parent
// continues moving. Preserve only this geometric offset until the next
// scale change, remount or return to normal layout.
fn layer_offset(anchor: &mut Option<(f64, f64)>, x: f64, scale: f64) -> f64 {
    if scale <= 0. || !scale.is_finite() {
        *anchor = None;
        return 0.;
    }
    let (start, dpi) = anchor.get_or_insert((x, scale));
    if *dpi != scale {
        *anchor = Some((x, scale));
        return 0.;
    }
    let delta = x - *start;
    (delta.round() - delta) / scale
}

#[derive(Default)]
pub struct Feedback {
    pub active: bool,
    pub scroll_max: f64,
    surface: Option<Surface>,
    key: Option<u64>,
    reduced: bool,
    buttons: HashMap<u64, Transition>,
    press: Option<(Action, Spring)>,
    last: f64,
    slots: Slots,
    pub(crate) clock_glyphs: crate::typeface::ClockGlyphs,
    pub(crate) icon_phase: IconPhase,
    finish: Option<f64>,
    badge: Option<Spring>,
    countdown: Option<Countdown>,
    rows_since: Option<f64>,
    row_origins: [Option<(f64, f64)>; 12],
    marquee: Option<(u64, bool, f64)>,
    failure: Option<(&'static str, f64)>,
    pub(super) shake: f64,
    pub(super) shaking: bool,
}

pub(super) fn ease_out(p: f64) -> f64 {
    cubic_bezier(p.clamp(0., 1.), 0.2, 0.8, 0.2, 1.)
}

// Start, pause and resume are actions of the same physical button. Keep its
// release spring through the glyph swap, as React does for the mounted node.
fn same_button(a: &Action, b: &Action) -> bool {
    let timer = |v: &Action| matches!(v, Action::Personal("start" | "pause" | "resume"));
    a == b || (timer(a) && timer(b))
}

impl Feedback {
    pub(super) fn begin(&mut self, ink: &Ink, s: &State, f: &Frame) {
        let switched = self.surface != Some(f.surface) || self.reduced != f.reduced;
        let dt = (ink.now - self.last).max(0.);
        self.last = ink.now;
        self.active = false;
        self.shaking = false;
        self.scroll_max = 0.;
        self.reduced = f.reduced;
        self.surface = Some(f.surface);
        if switched || self.key != Some(f.key) {
            self.row_origins.fill(None);
            self.icon_phase = IconPhase::Direct;
            self.buttons.clear();
            self.press = None;
            self.failure = None;
            self.marquee = None;
            self.key = Some(f.key);
        }
        self.buttons
            .retain(|_, state| std::mem::take(&mut state.seen));
        if switched {
            self.slots = Slots::default();
            self.finish = None;
            self.badge = None;
            self.countdown = None;
            self.rows_since = None;
        }
        if self.reduced {
            self.shake = 0.;
            return;
        }

        // Entering the last subpixel cell seeds the settled icon. A late
        // frame can step right over it. Complete the same handoff when the
        // reveal ends, but never for a direct mount or cancelled entrance.
        if f.reveal_finished
            || (f.content.scale == 1. && f.content.y > 0. && f.content.y < 1. / 256.)
        {
            self.icon_phase = match f.surface {
                Surface::Rich if scale(s) <= 1. => IconPhase::Panel,
                Surface::Rich | Surface::Alert => IconPhase::Vertical,
                _ => IconPhase::Direct,
            };
        }
        // Only controls whose ::before fill compresses need a spring.
        let pressed = ink.pressed.as_ref().filter(|a| {
            !f.surface.lab()
                && matches!(
                    a,
                    Action::Personal(_)
                        | Action::OpenSource
                        | Action::Stack
                        | Action::Collapse
                        | Action::Details
                        | Action::Dismiss
                        | Action::Follow
                        | Action::Back
                        | Action::Settings
                )
        });
        if let Some(action) = pressed {
            if self
                .press
                .as_ref()
                .is_none_or(|(a, _)| !same_button(a, action))
            {
                self.press = Some((action.clone(), Spring::new(1.)));
            }
        }
        if let Some((a, spring)) = &mut self.press {
            let target = if pressed.is_some_and(|b| same_button(a, b)) {
                0.94
            } else {
                1.
            };
            let step = if spring.target == target { dt } else { 0. };
            spring.target = target;
            if !spring.press(step) {
                self.active = true;
            } else if target == 1. {
                self.press = None;
            }
        }

        self.shake = 0.;
        if matches!(s.route, "failed" | "mismatch" | "unauthorized") {
            if self.failure.is_none_or(|(route, _)| route != s.route) {
                self.failure = Some((s.route, ink.now));
            }
            if let Some((_, start)) = self.failure {
                let t = (ink.now - start).max(0.) / 24.;
                if t < 5. {
                    self.shaking = true;
                    let x = [0., -3., 3., -3., 3., 0.];
                    let i = t as usize;
                    self.shake = x[i] + (x[i + 1] - x[i]) * t.fract();
                    self.active = true;
                }
            }
        } else {
            self.failure = None;
        }

        let count_visible = f.surface == Surface::Compact && !s.blocked() && !timer_selected(s);
        if count_visible != self.badge.is_some() {
            self.slots = Slots::default();
        }
        if count_visible {
            if let Some(badge) = &mut self.badge {
                self.active |= !badge.press(dt);
            } else {
                let mut spring = Spring::new(0.);
                spring.target = 1.;
                self.badge = Some(spring);
                self.active = true;
            }
        } else {
            self.badge = None;
        }
    }

    pub(super) fn press_scale(&self, a: &Action) -> f64 {
        self.press
            .as_ref()
            .filter(|(active, _)| same_button(active, a))
            .map_or(1., |(_, spring)| spring.x.clamp(0.9, 1.04))
    }
    pub(super) fn button(
        &mut self,
        ink: &Ink,
        action: &Action,
        enabled: bool,
        fill: Color,
    ) -> (Color, f64) {
        let hover = enabled && ink.hover.as_ref().is_some_and(|a| same_button(a, action));
        let active = enabled && ink.pressed.as_ref() == Some(action);
        // CSS transitions affect the element's background. Icon and timer
        // controls instead paint a separate ::before with a press spring.
        let transition = self.surface.is_some_and(Surface::lab)
            || (self.surface == Some(Surface::Alert) && *action == Action::Expand)
            || matches!(
                action,
                Action::Choose(_)
                    | Action::Toggle(_)
                    | Action::Mute
                    | Action::Quiet(_)
                    | Action::Refresh
            );
        let bg = match (active, hover) {
            (true, _) if transition => 0xffffff1a,
            (_, true) if transition => 0x2c2c2eff,
            (_, true) if fill == FILL || *action == Action::Stack => HOVER,
            (_, true) if *action == Action::OpenSource && fill != 0 => {
                let mut channels = fill.to_be_bytes();
                for channel in &mut channels[..3] {
                    *channel = (*channel as f64 * 1.12).round() as u8;
                }
                Color::from_be_bytes(channels)
            }
            _ => fill,
        };
        let target = Button {
            fill: bg,
            opacity: if enabled { 1. } else { 0.35 },
        };
        if self.reduced {
            return (target.fill, target.opacity);
        }
        let state = self.buttons.entry(key(action)).or_insert(Transition {
            from: target,
            to: target,
            since: ink.now,
            seen: true,
        });
        state.seen = true;
        let p = if state.from == state.to {
            1.
        } else {
            cubic_bezier((ink.now - state.since) / 120., 0.25, 0.1, 0.25, 1.)
        };
        let current = state.from.blend(state.to, p);
        if state.to != target {
            state.from = current;
            state.to = target;
            state.since = ink.now;
        }
        self.active |=
            current.opacity != target.opacity || (transition && current.fill != target.fill);
        (
            if transition {
                current.fill
            } else {
                target.fill
            },
            current.opacity,
        )
    }
    pub(super) fn badge_scale(&self) -> f64 {
        self.badge.map_or(1., |spring| spring.x)
    }
    // No report, row contents or bitmap is held between frames.
    pub(super) fn row_offset(&mut self, index: usize, x: f64, scale: f64, moving: bool) -> f64 {
        let Some(anchor) = self.row_origins.get_mut(index) else {
            return 0.;
        };
        if !moving {
            *anchor = None;
            return 0.;
        }
        layer_offset(anchor, x, scale)
    }

    pub(super) fn rows_elapsed(&mut self, now: f64, visible: bool) -> f64 {
        // Masking or clearing unmounts the rows. A reveal creates new range dots.
        if visible {
            now - *self.rows_since.get_or_insert(now)
        } else {
            self.rows_since = None;
            self.row_origins.fill(None);
            0.
        }
    }
    pub(super) fn countdown(&mut self, now: f64, target: f64) -> f64 {
        if self.reduced {
            return target;
        }
        let ring = self.countdown.get_or_insert(Countdown {
            from: target,
            target,
            changed: now,
        });
        let current = ring.value(now);
        if ring.target != target {
            ring.changed = now;
            ring.from = current;
            ring.target = target;
        }
        // The regular reading tick already repaints the small (<1px) steps.
        // Request extra frames for the 100 ms CSS interpolation on larger jumps.
        self.active |= (ring.from - ring.target).abs() > 1. / 90. && now - ring.changed < 100.;
        current
    }
    pub(super) fn timer_opacity(&mut self, now: f64, finished: bool) -> f64 {
        if self.reduced || !finished {
            self.finish = None;
            return 1.;
        }
        let t = (now - *self.finish.get_or_insert(now)).max(0.) / 600.;
        if t >= 2. {
            return 1.;
        }
        self.active = true;
        0.3 + 0.7 * (t.fract() * 2. - 1.).abs()
    }
    pub(super) fn marquee(&mut self, label: &str, active: bool, now: f64, distance: f64) -> f64 {
        if self.reduced || distance <= 1. {
            self.marquee = None;
            return 0.;
        }
        let mut hash = DefaultHasher::new();
        label.hash(&mut hash);
        let key = hash.finish();
        let (old, old_active, start) = self.marquee.get_or_insert((key, active, now));
        let duration = 2400. + distance / 0.03;
        if *old != key || (*old_active != active && (active || now - *start < duration)) {
            *start = now;
        }
        *old = key;
        *old_active = active;
        if now - *start >= duration {
            return 0.;
        }
        self.active = true;
        ((now - *start - 1200.) * 0.03).clamp(0., distance)
    }
}

// CSS 1ch uses the advance of zero without tracking. The colon instead
// follows the proportional glyph and inherits the hero letter-spacing.
#[derive(Clone, Copy)]
struct Advance {
    digit: f64,
    colon: f64,
}
impl Advance {
    fn for_size(c: &mut Canvas, size: f64) -> Self {
        if let Some((em, advance)) = c.feedback.slots.advance {
            if em == size {
                return advance;
            }
        }
        let digit = c.measure("0", size, 600);
        let colon = c.measure(":", size, 600) - if size >= 34. { 0.4 } else { 0. };
        let advance = Self {
            digit: layout_px(if digit > 0. { digit } else { size * 0.555 }),
            // A CSS length (1ch) truncates to layout units. An inline text
            // run reserves the next full layout unit to enclose its glyphs.
            colon: ((if colon > 0. { colon } else { size * 0.24 }) * 64.).ceil() / 64.,
        };
        if digit > 0. && colon > 0. {
            c.feedback.slots.advance = Some((size, advance));
        }
        advance
    }
    fn slot(&self, ch: char) -> f64 {
        if ch == ':' {
            self.colon
        } else {
            self.digit
        }
    }
    fn width(&self, value: &str) -> f64 {
        value.chars().map(|ch| self.slot(ch)).sum()
    }
}
pub(super) fn digits_width(c: &mut Canvas, value: &str, size: f64) -> f64 {
    Advance::for_size(c, size).width(value)
}

pub(super) fn digits(c: &mut Canvas, value: &str, mut x: f64, y: f64, size: f64) {
    let p = c
        .feedback
        .slots
        .progress(value, c.ink.now, c.feedback.reduced);
    c.feedback.active |= p < 1.;
    let h = layout_px(1.18 * size);
    let widths = Advance::for_size(c, size);
    let origin = c.physical(rect(x, 0., 1., 1.));
    let dx = c.feedback.slots.roll_offset(origin.x, origin.w);
    for (i, current) in value.chars().enumerate() {
        let w = widths.slot(current);
        // Each overflow-hidden slot clips both glyph layers, even when
        // still. Otherwise ink from e.g. a four can leak into the colon.
        if current.is_ascii_digit() {
            c.save();
            let slot = rect(x, y, w, h);
            if c.feedback.badge_scale() == 1. {
                c.clip_text(c.snap(slot));
            } else {
                c.clip_scaled_slot(slot);
            }
        }
        let prev = c.feedback.slots.previous.chars().nth(i);
        let moving =
            prev.filter(|&old| old != current && old.is_ascii_digit() && current.is_ascii_digit());
        // The slot and the rolling layer are composited separately. Round
        // their offsets separately too, then derive the old glyph from the
        // new one so the two baselines never drift a physical pixel apart.
        let current_y = if moving.is_some() {
            c.snap(rect(x, y, w, h)).y + c.snap_delta_y((1. - p) * h)
        } else {
            y
        };
        if let Some(old) = moving {
            let old_y = current_y - c.snap_delta_y(h);
            c.text(
                &old.to_string(),
                rect(x + dx, old_y, w + 2., h),
                size,
                600,
                WHITE,
                Left,
            );
        }
        c.text(
            &current.to_string(),
            rect(
                if moving.is_some() { x + dx } else { x },
                current_y,
                w + 2.,
                h,
            ),
            size,
            600,
            WHITE,
            Left,
        );
        if current.is_ascii_digit() {
            c.restore();
        }
        x += w;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reader_rows_release_their_own_phase_at_rest_masking_or_rescale() {
        let mut feedback = Feedback::default();
        let x = 200. - 1. / 64.;
        assert_eq!(feedback.row_offset(3, 200., 1., true), 0.);
        assert_eq!(feedback.row_offset(5, x, 1., true), 0.);
        assert_eq!(feedback.row_offset(3, x, 1., true), 1. / 64.);
        assert_eq!(feedback.row_offset(5, 200., 1., true), -1. / 64.);
        assert_eq!(feedback.row_offset(3, x, 1., false), 0.);
        assert_eq!(feedback.row_offset(3, x, 1., true), 0.);
        assert_eq!(feedback.row_offset(3, 250., 1.25, true), 0.);
        feedback.rows_elapsed(10., false);
        assert!(feedback.row_origins.iter().all(Option::is_none));
        assert_eq!(feedback.row_offset(5, 200., 1., true), 0.);
    }

    #[test]
    fn digit_layer_releases_its_subpixel_phase_only_at_rest_or_a_rescale() {
        let mut slots = Slots::default();
        slots.progress("25:00", 0., false);
        slots.progress("00:00", 100., false);
        assert_eq!(slots.roll_offset(155. - 1. / 64., 1.), 0.);
        slots.progress("00:00", 244., false);
        assert_eq!(slots.roll_offset(155., 1.), -1. / 64.);
        assert_eq!(slots.roll_offset(158., 1.), -1. / 64.);
        assert_eq!(slots.roll_offset(204., 1.25), 0.);
        slots.progress("00:00", 300., false);
        assert_eq!(slots.roll_offset(203.75, 1.25), 0.);
        assert!(slots.origin.is_none());
    }

    #[test]
    fn irregular_frame_times_do_not_change_the_resting_icon() {
        use crate::motion::{Layout, Motion};
        let mut result = vec![];
        for last in [290., 304., 318.] {
            let mut feedback = Feedback::default();
            let state = State::default();
            let mut motion = Motion::default();
            let rich = Layout {
                key: 1,
                surface: Surface::Rich,
                ..Layout::default()
            };
            motion.update(Layout::default(), 0.);
            let mut finished = 0;
            for t in [10., 110., 110. + last, 450., 480.] {
                let frame = motion.update(rich, t);
                finished += usize::from(frame.reveal_finished);
                feedback.begin(
                    &Ink {
                        now: t,
                        ..Default::default()
                    },
                    &state,
                    &frame,
                );
            }
            assert_eq!(finished, 1);
            result.push(feedback.icon_phase);
        }
        assert_eq!(result, [IconPhase::Panel; 3]);
    }
    #[test]
    fn translated_symbols_survive_resize_but_never_cross_owners_or_motion_policy() {
        let mut feedback = Feedback::default();
        let mut state = State::default();
        let mut f = Frame::default();
        let ink = Ink::default();
        f.surface = Surface::Rich;
        f.content.y = 0.0033;
        f.content.scale = 0.9999;
        feedback.begin(&ink, &state, &f);
        assert_eq!(feedback.icon_phase, IconPhase::Direct);
        f.content.scale = 1.;
        feedback.begin(&ink, &state, &f);
        assert_eq!(feedback.icon_phase, IconPhase::Panel);
        f.content.y = 0.;
        f.width += 5.;
        feedback.begin(&ink, &state, &f);
        assert_eq!(feedback.icon_phase, IconPhase::Panel);
        f.key += 1;
        feedback.begin(&ink, &state, &f);
        assert_eq!(feedback.icon_phase, IconPhase::Direct);
        state.settings["textScale"] = 2.into();
        f.content.y = 0.0033;
        feedback.begin(&ink, &state, &f);
        assert_eq!(feedback.icon_phase, IconPhase::Vertical);
        f.reduced = true;
        feedback.begin(&ink, &state, &f);
        assert_eq!(feedback.icon_phase, IconPhase::Direct);
        f.reduced = false;
        f.surface = Surface::Alert;
        f.content.y = 1. / 256.;
        feedback.begin(&ink, &state, &f);
        assert_eq!(feedback.icon_phase, IconPhase::Direct);
    }

    #[test]
    fn shake_layer_lifetime_includes_zero_crossings_and_respects_reduced_motion() {
        let mut feedback = Feedback::default();
        let mut state = State::default();
        let mut frame = Frame::default();
        let mut ink = Ink::default();
        feedback.begin(&ink, &state, &frame);
        state.route = "failed";
        for now in [0., 36., 60., 84.] {
            ink.now = now;
            feedback.begin(&ink, &state, &frame);
            assert!(feedback.shaking);
            assert_eq!(feedback.shake, 0.);
        }
        ink.now = 120.;
        feedback.begin(&ink, &state, &frame);
        assert!(!feedback.shaking);
        frame.reduced = true;
        feedback.begin(&ink, &state, &frame);
        assert!(!feedback.shaking);
        assert_eq!(feedback.shake, 0.);
    }

    #[test]
    fn changed_digits_retire_at_two_hundred_ms() {
        let mut slots = Slots::default();
        assert_eq!(slots.progress("25:00", 0., false), 1.);
        assert_eq!(slots.progress("24:59", 1000., false), 0.);
        assert!(slots.progress("24:59", 1199., false) < 1.);
        assert_eq!(slots.progress("24:59", 1200., false), 1.);
        assert!(slots.previous.is_empty());
        assert_eq!(slots.progress("24:58", 2000., true), 1.);
    }

    #[test]
    fn revealing_the_report_restarts_dot_travel_without_resetting_the_budget() {
        let mut feedback = Feedback::default();
        assert_eq!(feedback.rows_elapsed(100., true), 0.);
        assert_eq!(feedback.rows_elapsed(1800., true), 1700.);
        feedback.rows_elapsed(2000., false);
        assert_eq!(feedback.rows_elapsed(2400., true), 0.);
        assert_eq!(feedback.rows_elapsed(3136., true), 736.);
    }

    #[test]
    fn timer_release_survives_an_action_change_and_settles() {
        let mut feedback = Feedback::default();
        let state = State::default();
        let frame = Frame::default();
        let mut ink = Ink {
            pressed: Some(Action::Personal("start")),
            ..Default::default()
        };
        for tick in 0..=8 {
            ink.now = tick as f64 * 16.;
            feedback.begin(&ink, &state, &frame);
        }
        ink.pressed = None;
        feedback.begin(&ink, &state, &frame);
        assert!(feedback.press_scale(&Action::Personal("pause")) < 0.97);
        assert_eq!(feedback.press_scale(&Action::Personal("end")), 1.);
        for tick in 9..=64 {
            ink.now = tick as f64 * 16.;
            feedback.begin(&ink, &state, &frame);
        }
        assert_eq!(feedback.press_scale(&Action::Personal("pause")), 1.);
        assert!(!feedback.active);
    }

    #[test]
    fn hover_returns_from_the_interrupted_fill_and_stops_after_120_ms() {
        let state = State::default();
        let mut motion = crate::motion::Motion::default();
        let frame = motion.update(
            crate::motion::Layout {
                surface: Surface::Stack,
                ..Default::default()
            },
            0.,
        );
        let mut feedback = Feedback::default();
        let button = Action::Toggle("dock");
        let mut sample = |now, hover: bool| {
            let ink = Ink {
                now,
                hover: hover.then(|| button.clone()),
                ..Default::default()
            };
            feedback.begin(&ink, &state, &frame);
            let (color, _) = feedback.button(&ink, &button, true, CARD);
            (color, feedback.active)
        };
        assert_eq!(sample(0., false), (CARD, false));
        assert_eq!(sample(1., true), (CARD, true));
        let middle = sample(61., true);
        assert_ne!(middle.0, CARD);
        assert_eq!(sample(61., false), middle);
        assert_eq!(sample(181., false), (CARD, false));
    }

    #[test]
    fn label_traverses_once_and_restarts_on_hover() {
        let mut f = Feedback::default();
        for (now, expected) in [
            (0., 0.),
            (1200., 0.),
            (1700., 15.),
            (2200., 30.),
            (3400., 0.),
        ] {
            assert_eq!(f.marquee("x", false, now, 30.), expected);
        }
        assert_eq!(f.marquee("x", true, 5000., 30.), 0.);
        assert_eq!(f.marquee("x", true, 6700., 30.), 15.);
    }
}
