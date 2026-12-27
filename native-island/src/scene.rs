use crate::{
    content::{self, Feedback},
    draw::{Align, Canvas, Ink, LayerContent, Rect},
    motion::{Frame, Layer, Layout, Motion, Surface},
    state::{Action, State},
    window::{self, Env, Shadow},
};

/// CSSPlugin emits four decimal places for authored content transforms.
/// Apply that precision once at paint time, never to spring positions,
/// velocities or the values used for interruption and retargeting.
fn paint_layer(frame: &Frame, compact_label: bool, dpi: f64) -> (Layer, LayerContent) {
    let css = |n: f64| (n * 10_000.).round() / 10_000.;
    let layer = frame.content;
    let scale = css(layer.scale);
    let y = css(layer.y);
    let blur = css(layer.blur);
    // Staggered children and the scrolling label have their own composited
    // layers. A single transformed layer can retain its floating-point
    // opacity until the last filter sample.
    let kind = match frame.surface {
        Surface::Idle | Surface::Stack => LayerContent::Single,
        Surface::Compact if !compact_label => LayerContent::Single,
        _ => LayerContent::Grouped,
    };
    let opacity = if kind == LayerContent::Single
        && scale != 1.
        && !crate::blur::separate_passes(blur * scale * dpi)
    {
        css(layer.opacity)
    } else {
        (layer.opacity * 255.).round() / 255.
    };
    (
        Layer {
            opacity,
            scale,
            y,
            blur,
        },
        kind,
    )
}

/// A scaled panel paints about the canvas center in its own layer. Once
/// the scale clears, layout again distributes the available width in 1/64
/// DIP units. Keep the swipe and interrupted transition offsets in both.
fn content_left(frame: &Frame, layer: Layer, origin_x: f64, canvas_width: f64) -> f64 {
    let center = if layer.scale == 1. {
        (frame.shape.width * 32.).floor() / 64.
    } else {
        canvas_width * 0.5 - (origin_x - frame.shape.shift)
    };
    center - frame.width * 0.5 + frame.content_offset_x
}

// Content is clipped to the animated body. Keep extra rows for the
// independent satellite, the outgoing layout and the outer antialias ramp.
// Filtered layers keep their complete scratch area and filter support.
fn raster_height(frame: &Frame, env: &Env) -> u32 {
    let layer = frame.content;
    if layer.blur != 0. || layer.scale != 1. || layer.y != 0. {
        return env.height;
    }
    let g = frame.shape;
    let bottom = g.top + g.height.max(frame.height).max(g.satellite_geometry().1);
    let edge = 2. + env.scale;
    ((bottom * env.scale + edge).ceil() as u32).min(env.height)
}

// The SVG bridge follows the spring directly. The separate Minimal button
// retargets the 120 ms CSS opacity transition from the value already visible.
#[derive(Default)]
struct SatelliteOpacity {
    from: f64,
    target: f64,
    start: f64,
    initialized: bool,
}
impl SatelliteOpacity {
    fn update(&mut self, target: f64, now: f64, reduced: bool) -> (f64, bool) {
        if !self.initialized || reduced {
            self.from = target;
            self.target = target;
            self.initialized = true;
            return (target, false);
        }
        let progress = crate::motion::cubic_bezier((now - self.start) / 120., 0.25, 0.1, 0.25, 1.);
        let current = self.from + (self.target - self.from) * progress;
        if target != self.target {
            self.from = current;
            self.start = now;
            self.target = target;
        }
        (current, (target - current).abs() > 0.00001)
    }
}
#[derive(Default)]
pub struct Scene {
    pub(crate) tether: crate::tether::Tether,
    motion: Motion,
    satellite: SatelliteOpacity,
    presented: Option<(u64, State)>,
    feedback: Feedback,
    pub hits: Vec<(Rect, Action)>,
    pub scroll_max: f64,
    pub frame: Frame,
    engaged_epoch: Option<u64>,
}

impl Scene {
    pub fn reentry_status(&self) -> usize {
        if self.frame.content_offset_x != 0. {
            2
        } else if self.engaged_epoch == Some(self.frame.epoch) {
            3
        } else {
            1
        }
    }
    pub fn invalidate(&mut self) {
        self.tether.invalidate();
        self.engaged_epoch = None;
        self.motion.engage();
        self.frame.content_offset_x = 0.;
        self.satellite = Default::default();
        self.presented = None;
        self.feedback = Feedback::default();
        self.hits.clear();
        self.scroll_max = 0.;
    }
    pub fn paint(
        &mut self,
        state: &State,
        env: &Env,
        mut layout: Layout,
        ink: Ink,
    ) -> window::Frame {
        if layout.hidden
            || self
                .presented
                .as_ref()
                .is_some_and(|(_, s)| s.epoch != state.epoch)
        {
            self.invalidate();
        }
        self.tether.arrange(state, env, &mut layout);
        let peer = env.fusion.then(|| state.compact_peer()).flatten();
        let state = peer.as_ref().unwrap_or(state);
        let mut f = self.motion.update(layout, env.now);
        if f.content_offset_x != 0.
            && (state.hovered
                || state.focus_within
                || ink.hover.is_some()
                || ink.focus.is_some()
                || ink.pressed.is_some())
        {
            self.engaged_epoch = Some(f.epoch);
            self.motion.engage();
            f.content_offset_x = 0.;
        }
        self.frame = f;
        let mut result = window::Frame {
            epoch: state.epoch,
            expanded: state.view == "expanded",
            ..Default::default()
        };
        if layout.hidden {
            return result;
        }
        let unit = self.tether.advance(&f, env);
        let extra = unit
            .filter(|v| v.moving && !v.outside)
            .map_or(0., |v| v.bounds.y + v.bounds.h + 2.);
        let unit_rows = ((extra * env.scale).ceil() as u32).min(env.height);
        let Some(bitmap) = tiny_skia::Pixmap::new(env.width, raster_height(&f, env).max(unit_rows))
        else {
            return result;
        };
        let mut c = Canvas::new(bitmap, env.scale, ink, std::mem::take(&mut self.feedback));
        let (x, y) = f.origin(layout.canvas_width);
        c.position_host(x, y, f.shape.shift);
        let g = f.shape;
        let liquid = env.liquid && !f.reduced;
        let mut paths = if liquid {
            g.paths_with_bridge(true)
        } else {
            g.paths()
        };
        // The reader's LCD glyphs are scoped to opaque card layers. Only
        // the black shell beneath them moves into the GPUI scene.
        let hardware_shell = env.gpu;
        let bottom = g.top + g.height.max(g.satellite_geometry().1);
        let rows = (bottom * env.scale + 2. + env.scale).ceil() as u32;
        let visible_rows = rows.max(unit_rows).clamp(1, c.pixmap.height());
        if liquid && f.surface != Surface::Idle {
            result.light = Some(crate::lighting::Light::new(visible_rows, state.hovered));
        }
        crate::silhouette::paint_shell(
            &mut c.pixmap,
            &g,
            &paths,
            (x, y),
            env.scale,
            result.light.is_none() && (env.dark || state.settings["backgroundDark"] == true),
            hardware_shell.then_some(&mut result.shell),
        );
        if env.gpu {
            // The outer clip removes all ink below the shell and satellite.
            // Preserve the complete filter input but upload only visible rows.
            result.visible_rows = Some(visible_rows);
        }

        // A closing shell can keep its old layout until the handoff. Authorization
        // invalidation always wins, even for two objects with the same dimensions.
        // Same-surface revisions replace the mounted content immediately.
        // In particular a new compact label owns its 1200 ms hold from t=0.
        let mut content_frame = f;
        if f.surface == layout.surface {
            content_frame.key = layout.key;
            self.presented = Some((layout.key, state.presentation()));
        } else if let Some((_, old)) = &mut self.presented {
            // The outgoing layout keeps its own controls, but the personal
            // clock is live. Ending or resetting it during the exit starts
            // the digit roll immediately. Never refresh source data here.
            old.timer.clone_from(&state.timer);
        }
        // Back clears the panel immediately, while the Stack shell is still
        // leaving. Refresh its isolated snapshot once, only for the same
        // authorized object and never across a revoked epoch or a lab session.
        if f.surface == Surface::Stack && layout.surface == Surface::Rich && !state.unavailable() {
            if let Some((key, old)) = &mut self.presented {
                if *key == f.key
                    && old.panel != "none"
                    && old.selected == state.selected
                    && old.primary().map(|a| &a["version"])
                        == state.primary().map(|a| &a["version"])
                {
                    *old = state.presentation();
                }
            }
        }
        // After disposal only the empty reader may finish its exit.
        // Never retain or rehydrate a cleared report for that transition.
        let blank_reader = f.surface == Surface::LabRead
            && layout.surface == Surface::LabDone
            && state.lab.stage == "done"
            && state.lab.report.is_none();
        // A report alert mounts before the shell finishes the handoff. The
        // old content box and clip still determine its geometry on these
        // frames. Its controls remain inert until the normal reveal below.
        let mounting_alert = layout.surface == Surface::LabAlert
            && !f.surface.lab()
            && state.lab.stage == "alert"
            && !state.stale()
            && !state.unavailable();
        if mounting_alert {
            content_frame.surface = Surface::LabAlert;
        }
        // The generic completion check has no report or activity text. Its
        // transition can safely finish after close_lab has released all data.
        let exiting_check = f.surface == Surface::LabDone
            && state.lab.stage == "idle"
            && matches!(layout.surface, Surface::Compact | Surface::Idle);
        let visible =
            if f.surface == layout.surface || blank_reader || mounting_alert || exiting_check {
                Some(state)
            } else {
                self.presented
                    .as_ref()
                    .filter(|(key, _)| *key == f.key)
                    .map(|(_, s)| s)
            };
        // A torn-off solo clock already owns its digits. Let only the
        // unmarked host contract to the idle notch behind it.
        let torn = unit.is_some_and(|v| v.solo && v.loose && f.surface == Surface::Compact);
        if let Some(s) = visible.filter(|_| !torn) {
            c.save();
            c.clip_host(&paths.body, Rect::new(0., 0., g.width, g.height));
            let (l, kind) =
                paint_layer(&content_frame, s.settings["compactText"] == true, env.scale);
            let combined = unit.filter(|v| !v.solo && f.surface == Surface::Compact);
            if let Some(joined) = combined {
                // The joined activity keeps its own layout width throughout
                // pickup. The spring moves its origin, never its badge.
                content_frame.width = joined.activity_width;
            } else {
                c.translate(content_left(&f, l, x, layout.canvas_width), 0.);
            }
            content_frame.content = l;
            // Before a lab alert receives its own layout, the heading can
            // wrap past the outgoing line box. The growing host, not that
            // line box, limits how many lines participate in the filter.
            let extent = if mounting_alert {
                f.height.max(g.height)
            } else {
                f.height
            };
            let bounds = Rect::new(0., 0., f.width, extent);
            if l.opacity < 1. && l.blur == 0. && l.scale == 1. && l.y == 0. {
                c.isolate_fade(bounds);
            }
            if l.opacity >= 1. && l.blur <= 0. && l.scale == 1. && l.y == 0. {
                content::paint(&mut c, s, &content_frame);
            } else if paths.satellite.is_none() && unit.is_none() {
                // The independent minimal button, if present, must stay
                // above the panel. Keep those overlapping groups ordered.
                result.panel = c.panel(l, bounds, kind, |c| content::paint(c, s, &content_frame));
            } else {
                c.layer(l, bounds, kind, |c| content::paint(c, s, &content_frame));
            }
            c.restore();
            if !f.interactive || f.key != layout.key || f.content_offset_x != 0. {
                c.hits.clear();
            } else if combined.is_some() && peer.is_some() {
                if let Some(key) = &s.selected {
                    for (_, action) in &mut c.hits {
                        if *action == Action::Expand {
                            *action = Action::Choose(key.clone());
                        }
                    }
                }
            }
        }
        let (opacity, fading) = self.satellite.update(g.satellite, env.now, f.reduced);
        if let Some(circle) = &paths.satellite {
            let (left, top, size) = g.satellite_box(liquid);
            let snap = |v: f64| (v * 64.).floor() / 64.;
            // The Minimal button's border box follows the spring, but the
            // centered SVG keeps its own 16 DIP viewport as the box grows.
            let r = Rect::new(snap(left), snap(top), snap(size), snap(size));
            c.save();
            // In the liquid style the two lobes form one black material.
            // Fade only the icon so the neck never shows through the disc.
            if liquid {
                c.satellite(r);
            }
            c.group(r, (opacity * 255.).round() / 255., |c| {
                if !liquid {
                    c.satellite(r);
                }
                // Clip only the foreground to the painted button. The
                // native hit region is still built from the full path.
                let clip = c.snap(r);
                let radius = clip.w.min(clip.h).min(r.w) / 2.;
                let mask = tiny_skia::PathBuilder::from_circle(
                    (clip.x + clip.w / 2.) as f32,
                    (clip.y + clip.h / 2.) as f32,
                    radius as f32,
                );
                c.clip_path(mask.as_ref().unwrap_or(circle));
                let inset = (r.w - 16.) / 2.;
                if state.items.len() > 2 && !state.timer_secondary() {
                    c.text(
                        &(state.items.len() - 1).to_string(),
                        r,
                        13.,
                        600,
                        0xffffffff,
                        Align::Center,
                    );
                } else {
                    c.icon(
                        if state.timer_secondary() {
                            "timer"
                        } else {
                            "activity"
                        },
                        Rect::new(r.x + inset, r.y + inset, 16., 16.),
                        1.75,
                        0xffffffff,
                    );
                }
                if size > 12. && layout.satellite {
                    c.hit(r, Action::Satellite);
                }
            });
            c.restore();
        }
        if f.opacity < 1. {
            // The window opacity is a single eight-bit factor applied to
            // all premultiplied channels after the children have composited.
            result.opacity = Some((f.opacity.clamp(0., 1.) * 255.).round() as u8);
        }
        for p in paths.polygons.iter_mut().flatten() {
            p[0] += x;
        }
        result.polygons = paths.polygons;
        let unit_active =
            unit.is_some_and(|v| self.tether.render(v, &mut c, state, env, &f, &mut result));
        self.hits = c.hits;
        self.scroll_max = c.feedback.scroll_max;
        self.feedback = c.feedback;
        result.pixmap = Some(c.pixmap);
        if !env.gpu {
            result.finish_cpu();
        }
        // Keep the original contact and key kernels on the transparent
        // shadow window. The liquid style eases them in at Compact height.
        let mut shadow_alpha = f.shadow_alpha;
        if liquid && !layout.dismissing && g.shift == 0. && f.surface != Surface::Idle {
            let raised = ((g.height - 32.) / 8.).clamp(0., 1.);
            shadow_alpha = shadow_alpha.max(0.48 * raised);
        }
        if shadow_alpha > 0. {
            result.shadow = Some(Shadow {
                settled: f.settled && !f.active,
                width: g.width,
                height: g.height,
                radius: g.radius,
                top: g.top,
                alpha: shadow_alpha,
                shift: g.shift,
            });
        }
        result.animating = f.active || unit_active || self.feedback.active || fading;
        result.sample = f.settled
            && !result.animating
            && !unit.is_some_and(|v| v.moving)
            && !state.blocked()
            && !matches!(env.notification, 1..=4 | 6)
            && state.settings["privacy"] == false
            && state.settings["role"] != "none"
            && state.settings["locked"] == false
            && state.settings["fullscreen"] == false;
        if result.animating {
            result.next_ms = Some(env.frame_ms());
        }
        result
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn scaling_keeps_the_swiped_content_center_independent_of_flex_rounding() {
        let mut frame = Frame::default();
        frame.width = 372.;
        frame.shape.width = 371.99;
        frame.shape.shift = -17.25;
        frame.content_offset_x = 12.;
        let scaled = Layer {
            scale: 0.9994,
            ..Layer::default()
        };
        for width in [704., 705., 768., 768.5] {
            let (x, _) = frame.origin(width);
            let center = x + content_left(&frame, scaled, x, width) + frame.width * 0.5;
            assert_eq!(center, width * 0.5 - 17.25 + 12.);
        }
        let (x, _) = frame.origin(768.);
        let live = x + content_left(&frame, Layer::default(), x, 768.);
        assert_eq!(live, 198. - 1. / 64. - 17.25 + 12.);
    }

    #[test]
    fn paint_precision_preserves_motion_and_only_fades_simple_layers_once() {
        let mut frame = Frame::default();
        frame.surface = Surface::Stack;
        frame.content = Layer {
            opacity: 0.98618451,
            scale: 0.999447,
            y: 0.110521,
            blur: 0.165831,
        };
        let (panel, kind) = paint_layer(&frame, false, 1.);
        assert!(kind == LayerContent::Single);
        assert_eq!(
            (panel.scale, panel.opacity, panel.y, panel.blur),
            (0.9994, 0.9862, 0.1105, 0.1658)
        );
        assert_eq!(frame.content.opacity, 0.98618451);
        assert_eq!(frame.content.scale, 0.999447);
        frame.surface = Surface::Compact;
        let isolated = 251. / 255.;
        assert_eq!(paint_layer(&frame, true, 1.).0.opacity, isolated);
        assert_eq!(paint_layer(&frame, false, 1.).0.opacity, panel.opacity);
        frame.content.blur = 0.5;
        assert_eq!(paint_layer(&frame, false, 2.).0.opacity, isolated);
        frame.surface = Surface::Rich;
        assert_eq!(paint_layer(&frame, false, 1.).0.opacity, isolated);
    }

    #[test]
    fn splitting_keeps_the_secondary_hit_target_on_the_button_not_its_icon() {
        let _session = crate::typeface::initialize().unwrap();
        let state = State::default();
        let mut scene = Scene::default();
        let mut layout = Layout {
            surface: Surface::Compact,
            key: 1,
            ..Default::default()
        };
        let mut env = Env {
            width: 704,
            height: 622,
            scale: 1.,
            ..Default::default()
        };
        scene.paint(&state, &env, layout, Ink::default());
        layout.satellite = true;
        let mut saw_partial = false;
        for i in 1..=40 {
            env.now = f64::from(i) * 16.;
            let frame = scene.paint(
                &state,
                &env,
                layout,
                Ink {
                    now: env.now,
                    ..Default::default()
                },
            );
            let (_, size) = scene.frame.shape.satellite_geometry();
            let hit = scene
                .hits
                .iter()
                .find(|(_, action)| *action == Action::Satellite);
            assert_eq!(hit.is_some(), size > 12.);
            if let Some((button, _)) = hit {
                assert_eq!(button.w, (size * 64.).floor() / 64.);
                assert_eq!(button.w, button.h);
                saw_partial |= size < 35.;
                assert!(frame.polygons.len() >= 2);
            }
        }
        assert!(saw_partial);
        layout.satellite = false;
        env.now += 16.;
        scene.paint(
            &state,
            &env,
            layout,
            Ink {
                now: env.now,
                ..Default::default()
            },
        );
        assert!(!scene.hits.iter().any(|(_, a)| *a == Action::Satellite));
    }

    #[test]
    fn raster_includes_the_outgoing_layout_and_the_satellite_at_each_scale() {
        for scale in [1., 1.25, 1.5, 2., 2.25, 3.] {
            let env = Env {
                width: 1600,
                height: 1800,
                scale,
                ..Default::default()
            };
            let mut frame = Frame::default();
            frame.height = 32.;
            frame.shape.height = 32.;
            frame.shape.top = 8.;
            frame.shape.satellite = 1.;
            let rows = f64::from(raster_height(&frame, &env));
            assert!(rows >= 44. * scale + 2. && rows <= 44. * scale + 6.);
            frame.height = 280.;
            assert!(f64::from(raster_height(&frame, &env)) >= 288. * scale);
            frame.content.blur = 1.;
            assert_eq!(raster_height(&frame, &env), env.height);
        }
    }
    #[test]
    fn outgoing_counter_uses_the_reset_clock_until_the_content_handoff() {
        let _session = crate::typeface::initialize().unwrap();
        let mut state = State::default();
        state.reduced = false;
        state.timer.status = "running";
        state.timer.remaining = 1_499_000.;
        let mut scene = Scene::default();
        let compact = Layout {
            surface: Surface::Compact,
            key: 1,
            ..Default::default()
        };
        let mut env = Env {
            width: 704,
            height: 622,
            scale: 1.,
            ..Default::default()
        };
        let shown = scene.paint(&state, &env, compact, Ink::default());
        assert!(shown.pixmap.unwrap().height() < env.height);
        state.timer = Default::default();
        env.now = 16.;
        scene.paint(
            &state,
            &env,
            Layout::default(),
            Ink {
                now: env.now,
                ..Default::default()
            },
        );
        assert_eq!(scene.frame.surface, Surface::Compact);
        let (_, outgoing) = scene.presented.as_ref().unwrap();
        assert_eq!(outgoing.timer.status, "idle");
        assert_eq!(outgoing.timer.remaining, state.timer.remaining);
        assert!(state.timer.deadline.is_none());
    }
    #[test]
    fn satellite_retargets_without_restarting_and_reduced_clears_the_transition() {
        let mut fade = SatelliteOpacity::default();
        assert_eq!(fade.update(0., 0., false), (0., false));
        assert_eq!(fade.update(1., 16., false), (0., true));
        let (mid, active) = fade.update(0.2, 76., false);
        assert!(active && mid > 0.8 && mid < 0.81);
        assert_eq!(fade.update(0., 80., true), (0., false));
        assert_eq!(fade.update(0., 1000., false), (0., false));
    }
    #[test]
    fn reentering_unattended_panel_preserves_origin_until_engaged() {
        let _session = crate::typeface::initialize().unwrap();
        let mut s = State::default();
        s.reduced = false;
        let mut scene = Scene::default();
        let idle = Layout {
            canvas_width: 768.,
            ..Default::default()
        };
        let rich = Layout {
            key: 1,
            surface: Surface::Rich,
            ..idle
        };
        let render = |scene: &mut Scene, s: &State, layout, now| {
            let env = Env {
                width: 768,
                height: 300,
                scale: 1.,
                now,
                ..Default::default()
            };
            scene.paint(
                s,
                &env,
                layout,
                Ink {
                    now,
                    ..Default::default()
                },
            );
        };
        render(&mut scene, &s, idle, 0.);
        s.action(Action::Expand);
        for i in 0..=7 {
            render(&mut scene, &s, rich, 16. * i as f64);
        }
        s.action(Action::Collapse);
        for i in 0..=6 {
            render(&mut scene, &s, idle, 112. + 16. * i as f64);
        }
        s.action(Action::Expand);
        render(&mut scene, &s, rich, 208.);
        assert_eq!(scene.reentry_status(), 2);
        assert_eq!(scene.frame.content_offset_x, scene.frame.width / 2.);
        assert!(scene.hits.is_empty());
        s.action(Action::Hover(true));
        render(&mut scene, &s, rich, 224.);
        assert_eq!(scene.reentry_status(), 3);
        assert_eq!(scene.frame.content_offset_x, 0.);
        assert!(scene
            .hits
            .iter()
            .any(|(_, a)| *a == Action::Personal("start")));
        s.action(Action::Hover(false));
        render(&mut scene, &s, rich, 240.);
        assert_eq!(scene.reentry_status(), 3);
        assert_eq!(scene.frame.content_offset_x, 0.);
    }
    #[test]
    fn hidden_scene_releases_outgoing_content_and_hit_targets() {
        let mut scene = Scene::default();
        let mut s = State::default();
        let env = Env {
            width: 704,
            height: 622,
            scale: 1.,
            ..Default::default()
        };
        scene.paint(&s, &env, Layout::default(), Ink::default());
        assert!(!scene.hits.is_empty());
        s.epoch += 1;
        let out = scene.paint(
            &s,
            &env,
            Layout {
                hidden: true,
                ..Default::default()
            },
            Ink::default(),
        );
        assert!(scene.presented.is_none() && scene.hits.is_empty());
        assert!(out.pixmap.is_none() && out.next_ms.is_none());
    }
}
