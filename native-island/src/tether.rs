//! A compact unit has exactly one owner. Grabbing it suspends the normal
//! click/hold/swipe recognizer until the drop, cancellation or revocation.
//! All geometry uses main-client DIPs, even outside the fixed main HWND.
mod bridge;
mod paint;

use crate::{
    content::Feedback,
    draw::Rect,
    motion::{Frame, Layout, Spring, Surface},
    state::{Action, State},
    window::{Env, Event},
};

type Point = (f64, f64);
const PICKUP: f64 = 4.;
const ATTACH: f64 = 6.5;
const BREAK: f64 = 12.;
const CLEARANCE: f64 = 16.;
const MARGIN: f64 = 8.;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Unit {
    Clock,
    Activity,
}

impl Unit {
    fn action(self) -> Action {
        match self {
            Self::Clock => Action::Choose("timer".into()),
            Self::Activity => Action::Satellite,
        }
    }
}

#[derive(Clone, Copy)]
struct Spec {
    unit: Unit,
    size: Point,
    solo: bool,
    revision: u64,
}

impl Spec {
    fn current(s: &State, env: &Env) -> Option<Self> {
        if !env.fusion || s.surface() != "compact" || s.blocked() || s.lab.stage != "idle" {
            return None;
        }
        let clock = s.timer.status != "idle";
        let peer = s.satellite();
        let unit = if clock {
            Unit::Clock
        } else if peer {
            Unit::Activity
        } else {
            return None;
        };
        let z = s.settings["textScale"]
            .as_f64()
            .unwrap_or(1.)
            .clamp(1., 2.25);
        let width = if clock { 48. + 40. * z } else { 56. };
        let height = ((16. * z + 12.).max(36.) / 4.).ceil() * 4.;
        Some(Self {
            unit,
            size: (width, height),
            solo: clock && !peer && s.primary().is_none(),
            revision: s.dock_revision(),
        })
    }
}

#[derive(Clone, Copy, Debug)]
struct Contact {
    down: Point,
    offset: Point,
    target: Point,
    dragging: bool,
    linked: bool,
}

#[derive(Clone, Copy, Debug)]
struct Work {
    left: f64,
    width: f64,
    height: f64,
}

impl Work {
    fn from_env(env: &Env) -> Self {
        let (left, right) = env.work.unwrap_or((0., env.width as f64 / env.scale));
        Self {
            left,
            width: (right - left).max(1.),
            height: env.available_height.max(1.),
        }
    }
    fn normalize(self, p: Point) -> Point {
        ((p.0 - self.left) / self.width, p.1 / self.height)
    }
    fn resolve(self, p: Point) -> Point {
        (self.left + p.0 * self.width, p.1 * self.height)
    }
    fn bound(self, p: Point, size: Point, inset: f64) -> Point {
        let dx = (size.0 / 2. + inset).min(self.width / 2.);
        let dy = (size.1 / 2. + inset).min(self.height / 2.);
        (
            self.left + (p.0 - self.left).clamp(dx, (self.width - dx).max(dx)),
            p.1.clamp(dy, (self.height - dy).max(dy)),
        )
    }
    fn park(self, p: Point, size: Point, dock: Rect) -> Point {
        let p = self.bound(p, size, MARGIN);
        let gap = CLEARANCE + size.0 * 0.5;
        let (l, r) = (dock.x - gap, dock.x + dock.w + gap);
        let y = dock.y + dock.h + CLEARANCE + size.1 * 0.5;
        if p.0 <= l || p.0 >= r || p.1 >= y {
            return p;
        }
        // Minimize displacement, rejecting unavailable edges on small monitors.
        [(p.0, y), (l, p.1), (r, p.1)]
            .into_iter()
            .filter(|&q| distance(self.bound(q, size, MARGIN), q) < 1e-7)
            .min_by(|a, b| distance(*a, p).total_cmp(&distance(*b, p)))
            .unwrap_or_else(|| self.bound((p.0, y), size, MARGIN))
    }
}

fn centre(r: Rect) -> Point {
    (r.x + r.w / 2., r.y + r.h / 2.)
}
fn centered(p: Point, size: Point) -> Rect {
    Rect::new(p.0 - size.0 / 2., p.1 - size.1 / 2., size.0, size.1)
}
fn distance(a: Point, b: Point) -> f64 {
    (a.0 - b.0).hypot(a.1 - b.1)
}
fn connected(previous: bool, gap: f64) -> bool {
    if previous {
        gap < BREAK
    } else {
        gap <= ATTACH
    }
}
fn magnet(p: Point, dock: Rect) -> bool {
    let w = dock.w.max(168.);
    let c = centre(dock);
    (p.0 - c.0).abs() <= w * 0.5 + CLEARANCE
        && (p.1 - c.1).abs() <= dock.h.max(34.) * 0.5 + CLEARANCE
}

#[derive(Default)]
pub(crate) struct Tether {
    spec: Option<Spec>,
    activity_width: f64,
    dock: Option<Rect>,
    hit: Option<Rect>,
    // Only a unit kind and normalized center survive a temporary hide.
    parked: Option<(Unit, Point)>,
    contact: Option<Contact>,
    returning: bool,
    linked: bool,
    x: Spring,
    y: Spring,
    lift: Spring,
    tension: Spring,
    last: f64,
    feedback: Feedback,
}

#[derive(Clone, Copy)]
pub(crate) struct Visual {
    unit: Unit,
    pub activity_width: f64,
    pub bounds: Rect,
    pub loose: bool,
    pub solo: bool,
    pub moving: bool,
    pub outside: bool,
    pub active: bool,
    pressed: bool,
    bridge: f64,
    opacity: f64,
}

impl Tether {
    pub fn invalidate(&mut self) {
        let parked = self.parked.filter(|p| p.0 == Unit::Clock);
        *self = Self {
            parked,
            ..Self::default()
        };
    }

    pub fn status(&self) -> usize {
        if self.spec.is_none() {
            1
        } else if self.returning {
            6
        } else if self.dragging() {
            if self.linked {
                3
            } else {
                4
            }
        } else if self.parked.is_some() {
            5
        } else {
            2
        }
    }

    fn dragging(&self) -> bool {
        self.contact.is_some_and(|p| p.dragging)
    }
    fn loose(&self) -> bool {
        self.dragging() || self.parked.is_some()
    }
    pub fn floating_hit(&self, x: f64, y: f64) -> bool {
        self.parked.is_some() && self.hit.is_some_and(|r| r.contains(x, y))
    }

    fn cancel(&mut self) {
        if let Some(p) = self.contact.take().filter(|p| p.dragging) {
            self.returning = self.parked.is_none();
            self.linked = p.linked && self.returning;
            self.x.v = 0.;
            self.y.v = 0.;
        }
    }

    pub fn event(&mut self, s: &mut State, event: Event, env: &Env) -> bool {
        if matches!(event, Event::ReturnUnit) {
            if self.loose() {
                self.parked = None;
                self.contact = None;
                self.returning = self.spec.is_some();
                return true;
            }
            return false;
        }
        let (Some(spec), Some(dock)) = (self.spec, self.dock) else {
            return false;
        };
        if matches!(event, Event::Wake) {
            return false;
        }
        if Spec::current(s, env).is_none_or(|v| v.unit != spec.unit || v.revision != spec.revision)
        {
            self.contact = None;
            self.hit = None;
            return false;
        }
        let work = Work::from_env(env);
        match event {
            Event::Down(x, y) if self.hit.is_some_and(|r| r.contains(x, y)) => {
                let c = centre(self.hit.unwrap());
                // The solo notch is wider than its torn-off clock. Preserve
                // the grip, constrained to the pill so it cannot escape.
                let offset = (
                    (x - c.0).clamp(-spec.size.0 * 0.4, spec.size.0 * 0.4),
                    (y - c.1).clamp(-spec.size.1 * 0.4, spec.size.1 * 0.4),
                );
                let target = (x - offset.0, y - offset.1);
                self.contact = Some(Contact {
                    down: (x, y),
                    offset,
                    target,
                    dragging: false,
                    linked: self.parked.is_none(),
                });
                s.action(Action::Touch);
                true
            }
            _ if self.contact.is_none() => false,
            Event::Move(x, y) | Event::Up(x, y) => {
                let mut p = self.contact.unwrap();
                let released = matches!(event, Event::Up(..));
                if !p.dragging && distance(p.down, (x, y)) >= PICKUP {
                    p.dragging = true;
                    self.returning = false;
                    self.x = Spring::new(p.target.0);
                    self.y = Spring::new(p.target.1);
                    self.last = env.now;
                    self.tension = Spring::new(if p.linked { 24. } else { 0. });
                    self.linked = p.linked;
                }
                if p.dragging {
                    p.target = work.bound((x - p.offset.0, y - p.offset.1), spec.size, 0.);
                    let gap = bridge::gap(dock, centered(p.target, spec.size));
                    p.linked = connected(p.linked, gap);
                }
                if !released {
                    self.contact = Some(p);
                    return true;
                }
                self.contact = None;
                if !p.dragging {
                    if self.hit.is_some_and(|r| r.contains(x, y)) {
                        s.action(spec.unit.action());
                    }
                } else if p.linked || magnet(p.target, dock) {
                    self.parked = None;
                    self.returning = true;
                    self.linked = p.linked;
                } else {
                    let landing = work.park(p.target, spec.size, dock);
                    self.parked = Some((spec.unit, work.normalize(landing)));
                    self.linked = false;
                }
                // A fast release should not carry the pill past its target.
                if p.dragging {
                    self.x.v *= 0.25;
                    self.y.v *= 0.25;
                }
                true
            }
            Event::Key(0x1b, _) | Event::Cancel => {
                self.cancel();
                true
            }
            Event::Outside
            | Event::Open
            | Event::Business(_)
            | Event::Focus(false)
            | Event::Context(..) => {
                self.cancel();
                false
            }
            Event::Leave | Event::Wheel(_) | Event::Key(..) | Event::KeyUp(_) => true,
            _ => false,
        }
    }

    pub fn arrange(&mut self, s: &State, env: &Env, layout: &mut Layout) {
        if s.timer.status == "idle" && self.parked.is_some_and(|v| v.0 == Unit::Clock) {
            self.parked = None;
        }
        let Some(spec) =
            Spec::current(s, env).filter(|_| !layout.hidden && layout.surface == Surface::Compact)
        else {
            if self.spec.is_some() {
                self.invalidate();
            }
            return;
        };
        if self
            .spec
            .is_none_or(|old| old.unit != spec.unit || old.revision != spec.revision)
        {
            self.invalidate();
            self.parked = self.parked.filter(|p| p.0 == spec.unit);
        }
        let mut spec = spec;
        layout.satellite = false;
        if self.loose() {
            if spec.solo {
                layout.surface = Surface::Idle;
            }
        } else if !spec.solo {
            layout.extension = spec.size.0;
            // Reserve space for the main source and its count on a narrow
            // display. The floating capsule regains its natural size.
            spec.size.0 = spec.size.0.min((layout.size().0 - 64.).max(spec.size.1));
            layout.extension = spec.size.0;
        }
        self.spec = Some(spec);
        self.activity_width = (layout.size().0 - layout.extension).max(64.);
        if self.contact.is_some() || self.returning {
            layout.peek = false;
            layout.pressed = spec.solo && !self.loose() && !self.returning;
        }
    }

    pub fn advance(&mut self, f: &Frame, env: &Env) -> Option<Visual> {
        let spec = self.spec?;
        let (x, y) = f.origin(env.width as f64 / env.scale);
        let dock = Rect::new(x, y, f.shape.width, f.shape.height);
        let previous = self.dock.replace(dock);
        let dt = (env.now - self.last).clamp(0., 80.);
        self.last = env.now;
        self.hit = None;
        let (w, h) = spec.size;
        let slot = if spec.solo {
            centre(dock)
        } else if self.returning {
            // Aim at the final slot, not the moving right edge. The clock
            // clears the activity count before settling vertically.
            (centre(dock).0 + self.activity_width * 0.5, centre(dock).1)
        } else {
            (x + dock.w - w * 0.5, y + dock.h * 0.5)
        };
        let work = Work::from_env(env);
        let dragging = self.dragging();
        let detached = self
            .parked
            .map(|(_, p)| work.park(work.resolve(p), spec.size, dock));
        let target = self
            .contact
            .filter(|p| p.dragging)
            .map(|p| p.target)
            .or(detached)
            .unwrap_or(slot);
        let loose = dragging || detached.is_some();
        let pressed = self.contact.is_some() && !dragging;
        let mut active = false;
        let snap = f.reduced || previous.is_none() || (!loose && !self.returning);
        let rate = if dragging { 54. } else { 23. };
        let horizontal = if self.returning && !spec.solo {
            48.
        } else {
            rate
        };
        // When returning from below, let the horizontal spring make room
        // before sliding over the badge baseline. Tie acceleration to the
        // actual shell width, including interrupted and delayed frames.
        let available = dock.w - self.activity_width;
        let vertical = if self.returning && !spec.solo && self.y.x > dock.y + dock.h {
            let room = ((available / w - 0.70) / 0.25).clamp(0., 1.);
            7. + (rate - 7.) * room * room * (3. - 2. * room)
        } else {
            rate
        };
        active |= follow(&mut self.x, target.0, horizontal, dt, snap);
        active |= follow(&mut self.y, target.1, vertical, dt, snap);
        active |= follow(
            &mut self.lift,
            if dragging { 1. } else { 0. },
            38.,
            dt,
            f.reduced,
        );
        if self.returning && !active {
            self.returning = false;
        }
        let point = (self.x.x, self.y.x);
        let scale = 1. + 0.04 * self.lift.x;
        let size = (w * scale, h * scale);
        let pos = if loose || self.returning {
            work.bound(point, size, 0.)
        } else {
            point
        };
        let bounds = centered(pos, size);
        let gap = bridge::gap(dock, centered(pos, spec.size));
        self.linked = (dragging || self.returning) && connected(self.linked, gap);
        let overlap = ((gap + 24.) / 16.).clamp(0., 1.);
        let tension = if self.linked && !f.reduced {
            24. * overlap * overlap * (3. - 2. * overlap)
        } else {
            0.
        };
        active |= follow(&mut self.tension, tension, 44., dt, f.reduced);
        let moving = loose || self.returning;
        // A new unit enters from the trailing edge. Do not draw across
        // the main badge when the shell has only just begun to expand.
        let ink_width = match spec.unit {
            Unit::Clock => w - 24.,
            Unit::Activity => 20.,
        };
        let threshold = (w + ink_width) * 0.5 - 4.;
        let phase = ((available - threshold) / (w - threshold)).clamp(0., 1.);
        let reveal = phase * phase * (3. - 2. * phase);
        let ready = f.surface == Surface::Compact && f.interactive && f.content_offset_x == 0.;
        if moving || (ready && (spec.solo || available + 0.5 >= w)) {
            self.hit = Some(if spec.solo && !moving { dock } else { bounds });
        }
        if !moving && (spec.solo || f.surface != Surface::Compact) {
            return None;
        }
        let safe = 3. / env.scale;
        let outside = moving
            && gap > BREAK
            && (bounds.x < safe
                || bounds.x + bounds.w > env.width as f64 / env.scale - safe
                || bounds.y + bounds.h > (env.height as f64 / env.scale - safe).min(176.));
        let opacity = if self.returning && spec.solo {
            // The full-size clock can still be waiting for its reveal
            // when the pill reaches the notch. Cross-fade the whole group
            // so that its black fill cannot mask the returning label.
            let incoming = if f.surface == Surface::Compact {
                f.content.opacity
            } else {
                0.
            };
            (distance(pos, slot) / 34.)
                .clamp(0., 1.)
                .max((1. - incoming).powi(2))
        } else if moving {
            1.
        } else {
            f.content.opacity * reveal
        };
        Some(Visual {
            unit: spec.unit,
            activity_width: self.activity_width,
            bounds,
            loose,
            solo: spec.solo,
            moving,
            pressed,
            outside,
            active,
            opacity,
            bridge: self.tension.x,
        })
    }
}

// Closed-form critically damped response. Pointer retargets preserve velocity,
// including when several WM_MOUSEMOVEs are coalesced into one render.
fn follow(axis: &mut Spring, target: f64, rate: f64, ms: f64, snap: bool) -> bool {
    axis.target = target;
    if !snap {
        let seconds = ms * 0.001;
        let offset = axis.x - target;
        let carry = axis.v + rate * offset;
        let decay = (-rate * seconds).exp();
        axis.x = target + (offset + carry * seconds) * decay;
        axis.v = (axis.v - rate * carry * seconds) * decay;
        if axis.v.abs() > 0.35 || (axis.x - target).abs() > 0.02 {
            return true;
        }
    }
    axis.finish();
    false
}

#[cfg(test)]
mod tests;
