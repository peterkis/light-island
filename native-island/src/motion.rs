//! Desktop counterpart of useClinicalLayout. One synchronous, finite timeline
//! owns the shell, input contour, content handoff and child reveals. Its only
//! content identifier is an opaque revision. No source or report data is held.
mod easing;
mod geometry;
#[cfg(test)]
mod tests;

pub(crate) use easing::{cubic_bezier, Spring};
use geometry::radius_at;
pub use geometry::{Paths, Shape};
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Surface {
    #[default]
    Idle,
    Compact,
    Alert,
    Rich,
    Stack,
    LabAlert,
    LabSum,
    LabRead,
    LabDone,
}

impl Surface {
    pub fn lab(self) -> bool {
        matches!(
            self,
            Self::LabAlert | Self::LabSum | Self::LabRead | Self::LabDone
        )
    }

    fn compact(self) -> bool {
        matches!(self, Self::Idle | Self::Compact)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Layout {
    pub surface: Surface,
    pub key: u64,
    pub available: f64,
    pub height: f64,
    pub canvas_width: f64,
    pub text_scale: f64,
    pub floating: bool,
    pub top_reserved: bool,
    pub reduced: bool,
    pub hidden: bool,
    pub peek: bool,
    pub pressed: bool,
    pub satellite: bool,
    /// Extra room inside a compact host for a joined, draggable unit.
    pub extension: f64,
    pub shift: f64,
    pub dragging: bool,
    /// Pointer velocity in DIP/ms.
    pub drag_velocity: f64,
    pub dismissing: bool,
}

impl Default for Layout {
    fn default() -> Self {
        Self {
            surface: Surface::Idle,
            key: 0,
            available: 1200.,
            height: 900.,
            canvas_width: 704.,
            text_scale: 1.,
            floating: false,
            top_reserved: false,
            reduced: false,
            hidden: false,
            peek: false,
            pressed: false,
            satellite: false,
            extension: 0.,
            shift: 0.,
            dragging: false,
            drag_velocity: 0.,
            dismissing: false,
        }
    }
}

#[derive(Clone, Copy, Debug, Serialize)]
pub struct Layer {
    pub opacity: f64,
    pub scale: f64,
    pub y: f64,
    pub blur: f64,
}

impl Default for Layer {
    fn default() -> Self {
        Self {
            opacity: 1.,
            scale: 1.,
            y: 0.,
            blur: 0.,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, Serialize)]
pub struct Frame {
    pub shape: Shape,
    /// Presented content, which may still be exiting. Discard revoked content
    /// in the caller even when this key differs from the requested revision.
    pub key: u64,
    pub surface: Surface,
    pub width: f64,
    pub height: f64,
    pub opacity: f64,
    pub shadow_alpha: f64,
    pub content: Layer,
    /// Origin of the content box relative to its normal centered position.
    /// Independent of the silhouette, press and pointer shifts.
    pub content_offset_x: f64,
    pub content_ms: f64,
    pub reduced: bool,
    /// Active includes the tail of the content timeline after geometry settles.
    pub active: bool,
    pub settled: bool,
    pub interactive: bool,
    pub epoch: u64,
    pub sequence: u64,
    pub velocity_x: f64,
    pub velocity_y: f64,
    /// A completed entrance has a well-defined final raster even if the
    /// scheduler stepped over the last subpixel sample. Not a new pose.
    #[serde(skip)]
    pub(crate) reveal_finished: bool,
    stagger_ms: Option<f64>,
}

impl Frame {
    pub fn origin(&self, canvas_width: f64) -> (f64, f64) {
        // The flex container distributes its free space in 1/64 DIP units.
        // Translation due to a swipe is composited *after* this layout step.
        let units = (canvas_width * 64.).floor() - (self.shape.width * 64.).floor();
        (
            (units / 2.).floor() / 64. + self.shape.shift,
            self.shape.top,
        )
    }

    /// This child transform is local to the top-centered content layer.
    pub fn stagger(&self, index: usize) -> Layer {
        let Some(elapsed) = self.stagger_ms else {
            return Layer::default();
        };
        let lab = self.surface.lab();
        let duration = if lab { 420. } else { 200. };
        let t = elapsed - 40. * index.min(11) as f64;
        let opacity = easing::enter(t / duration, lab);
        Layer {
            opacity,
            y: (if lab { 8. } else { 4. }) * (1. - opacity),
            ..Layer::default()
        }
    }
}

#[derive(Default)]
struct Physics {
    width: Spring,
    height: Spring,
    radius: Spring,
    top: Spring,
    ear: Spring,
    satellite: Spring,
    shift: Spring,
}

#[derive(Clone, Copy, Default)]
struct Profile {
    width: (f64, f64),
    height: (f64, f64),
}

const EXPAND: (f64, f64) = (190., 22.);
const COLLAPSE: (f64, f64) = (260., 28.);
const MORPH: (f64, f64) = (320., 26.);
const HEIGHT: (f64, f64) = (210., 23.);
const PRESS: (f64, f64) = (400., 24.);
const PEEK: (f64, f64) = (300., 30.);

impl Profile {
    fn select(layout: Layout, closing: bool, changed: bool) -> Self {
        if layout.surface.lab() {
            let width = if layout.surface == Surface::LabDone {
                MORPH
            } else {
                EXPAND
            };
            return Self {
                width,
                height: HEIGHT,
            };
        }
        if layout.surface.compact() && !changed {
            let pair = if layout.pressed { PRESS } else { PEEK };
            return Self {
                width: pair,
                height: pair,
            };
        }
        let width = if !layout.surface.compact() {
            EXPAND
        } else if closing {
            COLLAPSE
        } else {
            MORPH
        };
        Self {
            width,
            height: if closing { COLLAPSE } else { HEIGHT },
        }
    }
}

impl Physics {
    fn retarget(&mut self, target: Shape, layout: Layout, was_lab: bool, painted: Shape) {
        // At the generic → reader boundary, convert the derivative of the
        // height-dependent radius into the independent reader spring velocity.
        if layout.surface.lab() && !was_lab {
            self.radius.x = painted.radius;
            let h = self.height.x;
            self.radius.v = (radius_at(h + 0.1) - radius_at(h)) / 0.1 * self.height.v;
        }
        self.width.target = target.width;
        self.height.target = target.height;
        self.radius.target = target.radius;
        self.top.target = target.top;
        self.ear.target = target.ear;
        self.satellite.target = target.satellite;
        self.shift.target = target.shift;
        if layout.dragging {
            self.shift.x = target.shift;
            self.shift.v = layout.drag_velocity * 1000.;
        }
    }

    fn finish(&mut self, dragging: bool) {
        for spring in [
            &mut self.width,
            &mut self.height,
            &mut self.radius,
            &mut self.ear,
            &mut self.top,
            &mut self.satellite,
        ] {
            spring.finish();
        }
        if !dragging {
            self.shift.finish();
        }
    }

    fn tick(&mut self, layout: Layout, profile: Profile, dt: f64) -> bool {
        let (k, c) = profile.width;
        let (h, damping) = profile.height;
        // Always advance all axes. Short-circuiting on the first moving axis
        // would serialize the width, height, dock and satellite animations.
        [
            self.width.step(k, c, dt),
            self.height.step(h, damping, dt),
            !layout.surface.lab() || self.radius.step(k, c, dt),
            self.top.step(MORPH.0, MORPH.1, dt),
            self.ear.step(MORPH.0, MORPH.1, dt),
            self.satellite.step(MORPH.0, MORPH.1, dt),
            layout.dragging || self.shift.step(MORPH.0, MORPH.1, dt),
        ]
        .into_iter()
        .all(|rest| rest)
    }

    fn shape(&self, lab: bool, limit: f64, neck: bool) -> Shape {
        Shape {
            width: self.width.x,
            height: self.height.x,
            radius: if lab {
                self.radius.x
            } else {
                radius_at(self.height.x)
            },
            top: self.top.x.max(0.),
            ear: self.ear.x.max(0.),
            shift: self.shift.x.clamp(-limit, limit),
            satellite: self.satellite.x.clamp(0., 1.),
            neck,
        }
    }
}

#[derive(Default)]
enum Transition {
    #[default]
    Still,
    Exit(Layer),
    Pending,
    Enter,
}

#[derive(Default)]
pub struct Motion {
    physics: Physics,
    profile: Profile,
    layout: Option<Layout>,
    started: f64,
    last: f64,
    satellite_started: f64,
    dismissal_started: Option<f64>,
    revealed: f64,
    entering: f64,
    closing: bool,
    changed: bool,
    transition: Transition,
    interrupted_reveal: bool,
    frame: Frame,
}

impl Motion {
    fn reveal(&mut self, layout: Layout, now: f64, immediate: bool) {
        let f = &mut self.frame;
        f.content_offset_x = 0.;
        self.interrupted_reveal = false;
        f.key = layout.key;
        f.surface = layout.surface;
        (f.width, f.height, _) = layout.size();
        f.stagger_ms = None;
        self.revealed = now;
        self.transition = if immediate {
            f.content = Layer::default();
            Transition::Still
        } else if self.closing || layout.reduced {
            // A reveal requested during settle() or a direct reduced-mode
            // handoff starts on the following paint. The preceding content
            // transform survives just this turn, never a sensitive payload.
            if layout.reduced {
                f.content = Layer::default();
            }
            Transition::Pending
        } else {
            self.entering = now;
            Transition::Enter
        };
    }

    fn begin(&mut self, layout: Layout, target: Shape, now: f64) {
        let first = self.layout.is_none();
        let previous = self.layout.replace(layout).unwrap_or_default();
        if previous.satellite != layout.satellite {
            self.satellite_started = now;
        }
        let f = &mut self.frame;
        let returning = self.interrupted_reveal
            && matches!(self.transition, Transition::Exit(_))
            && self.closing;
        self.interrupted_reveal = false;
        f.content_offset_x = 0.;
        f.epoch += 1;
        f.sequence = 0;
        f.reduced = layout.reduced;
        self.started = now;
        self.changed = f.key != layout.key || f.surface != layout.surface;
        self.closing = target.width < f.shape.width || target.height < f.shape.height;
        self.profile = Profile::select(layout, self.closing, self.changed);
        self.physics
            .retarget(target, layout, previous.surface.lab(), f.shape);
        f.settled = first || layout.hidden || layout.reduced;
        if f.settled {
            self.dismissal_started = None;
            self.physics.finish(layout.dragging && !layout.reduced);
            f.shape = target;
            self.reveal(layout, now, first || layout.hidden);
        } else if self.changed {
            self.interrupted_reveal = self.closing
                && f.surface == Surface::Rich
                && matches!(self.transition, Transition::Enter)
                && f.content.scale < 1.;
            // Interrupted tweens resume from CSS's four-decimal inline values.
            let css = |v: f64| (v * 10_000.).round() / 10_000.;
            let from = f.content;
            self.transition = Transition::Exit(Layer {
                opacity: css(from.opacity),
                scale: css(from.scale),
                blur: css(from.blur),
                y: css(from.y),
            });
        } else {
            // A collapse can be reversed while the same incoming panel is
            // still mounted. The original inline transform then relinquishes
            // its -50% translation, leaving the box anchored by its left edge.
            (f.width, f.height, _) = layout.size();
            if returning {
                f.content_offset_x = f.width / 2.;
            }
            f.content = Layer::default();
            f.stagger_ms = None;
            self.transition = Transition::Still;
        }
    }

    fn content(&mut self, layout: Layout, now: f64) {
        self.frame.reveal_finished = false;
        let elapsed = now - self.started;
        let outgoing = matches!(self.transition, Transition::Exit(_));
        if outgoing && (self.frame.settled || (!self.closing && elapsed >= 90.)) {
            // The timeout schedules a paint, not a partial tween at 90 ms.
            self.reveal(layout, now, false);
        } else if matches!(self.transition, Transition::Pending) && now > self.revealed {
            self.entering = now;
            self.transition = Transition::Enter;
        }
        let f = &mut self.frame;
        f.content_ms = now - self.revealed;
        let lab = layout.surface.lab();
        match self.transition {
            Transition::Still | Transition::Pending => {}
            Transition::Exit(from) => {
                // The original ticker has a 240 Hz ceiling. A subframe event
                // just before paint must not start the exit a frame early.
                let p = if elapsed < 1000. / 240. {
                    0.
                } else {
                    easing::exit(elapsed / 120., lab)
                };
                let blur = if self.closing { 8. } else { 6. };
                let scale = if self.closing || lab { 1. } else { 0.96 };
                f.content = Layer {
                    opacity: from.opacity * (1. - p),
                    blur: from.blur + (blur - from.blur) * p,
                    scale: from.scale + (scale - from.scale) * p,
                    y: from.y,
                };
            }
            Transition::Enter => {
                let age = now - self.entering;
                let duration = if layout.reduced { 150. } else { 320. };
                let last = if layout.reduced {
                    duration
                } else {
                    match layout.surface {
                        Surface::LabRead => 860.,
                        Surface::LabAlert | Surface::LabSum => 540.,
                        _ => duration,
                    }
                };
                if age >= last {
                    self.transition = Transition::Still;
                    f.reveal_finished = !layout.reduced;
                    f.content = Layer::default();
                    f.stagger_ms = None;
                } else if layout.reduced {
                    f.content.opacity = age / duration;
                } else {
                    let p = easing::enter(age / duration, lab);
                    f.content = Layer {
                        opacity: p,
                        blur: 12. * (1. - p),
                        y: 8. * (1. - p),
                        scale: if lab { 1. } else { 0.96 + 0.04 * p },
                    };
                    f.stagger_ms = Some(age);
                }
            }
        }
        f.interactive =
            !layout.hidden && !layout.dismissing && !matches!(self.transition, Transition::Exit(_));
        if layout.dismissing && now > self.started {
            // CSS starts the transition on the first changed shell paint,
            // while the input deadline runs from the gesture event itself.
            self.dismissal_started.get_or_insert(now);
        }
        f.opacity = if layout.hidden {
            0.
        } else if let Some(start) = self.dismissal_started {
            (1. - (now - start) / 200.).max(0.)
        } else {
            1.
        };
        f.shadow_alpha =
            if layout.reduced || layout.hidden || layout.dismissing || f.shape.shift != 0. {
                0.
            } else {
                ((f.shape.height - 37.8) / 50.2).clamp(0., 1.)
            };
        f.active = !layout.hidden
            && if layout.dismissing {
                elapsed < 200.
            } else {
                !f.settled || !matches!(self.transition, Transition::Still)
            };
    }

    /// Restore the centered origin on engagement. The reference leaves its
    /// right-hand buttons clipped even when the user tries to operate them.
    pub fn engage(&mut self) {
        self.frame.content_offset_x = 0.;
        self.interrupted_reveal = false;
    }
    /// Call on input and while the returned frame is active. Retargeting
    /// changes the goals alone, leaving position and velocity continuous.
    pub fn update(&mut self, layout: Layout, now: f64) -> Frame {
        let now = now.max(self.last);
        let (target, shift_limit) = layout.target();
        if self.layout != Some(layout) {
            // Pointer moves are coalesced at paint boundaries. Present the
            // previous shift before retargeting, even when every frame brings
            // another move. Otherwise a stream of moves could starve painting.
            if let Some(previous) = self.layout.filter(|p| {
                layout.dragging
                    && !layout.reduced
                    && !layout.hidden
                    && now > self.last
                    && p.surface == layout.surface
                    && p.key == layout.key
            }) {
                let shift = &mut self.physics.shift;
                if !previous.dragging {
                    shift.step(MORPH.0, MORPH.1, now - self.last);
                }
                self.frame.shape.shift = shift.x.clamp(-shift_limit, shift_limit);
            }
            self.begin(layout, target, now);
        } else if !self.frame.settled && now > self.last {
            let elapsed = now - self.started;
            // Preserve the last visible drag state for the undo transition.
            // A dismissal deadline between paints is not another spring step.
            if (!self.closing || elapsed >= 40.) && (!layout.dismissing || elapsed < 200.) {
                if !layout.dismissing {
                    // During collapse's 40 ms hold the previous shell is
                    // still on screen. Finish its fade before the first draw.
                    self.dismissal_started = None;
                }
                let rest = self.physics.tick(layout, self.profile, now - self.last);
                // No asynchronous compositor IPC. Bound a delayed message loop
                // to the same finite watchdog budget and commit the final frame.
                if elapsed >= 3000. || (rest && (!self.changed || elapsed >= 90.)) {
                    self.physics.finish(layout.dragging);
                    self.frame.shape = target;
                    self.frame.settled = true;
                } else {
                    self.frame.shape = self.physics.shape(
                        layout.surface.lab(),
                        shift_limit,
                        now - self.satellite_started < 400.,
                    );
                }
            }
        }
        self.last = now;
        self.content(layout, now);
        self.frame.velocity_x = self.physics.width.v;
        self.frame.velocity_y = self.physics.height.v;
        self.frame.sequence += 1;
        self.frame
    }
}
