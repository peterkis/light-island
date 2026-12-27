use super::*;

fn scene(surface: Surface) -> Layout {
    Layout {
        surface,
        height: 1080.,
        ..Layout::default()
    }
}

fn close(actual: f64, expected: f64) {
    assert!(
        (actual - expected).abs() < 1e-9,
        "expected {expected}, got {actual}"
    );
}

#[test]
fn resting_sizes_match_the_generated_clinical_and_reader_tokens() {
    use Surface::*;
    let ui: serde_json::Value =
        serde_json::from_str(include_str!("../../../src/clinical/tokens.json")).unwrap();
    let lab: serde_json::Value =
        serde_json::from_str(include_str!("../../../src/clinical/lab-reader/tokens.json")).unwrap();
    for (surface, w, h, radius) in [
        (Idle, "idle/width", "idle/height", "idle/bottomRadius"),
        (
            Compact,
            "compact/width",
            "compact/minHeight",
            "compact/bottomRadius",
        ),
        (Alert, "alert/width", "alert/height", "alert/radius"),
        (
            Rich,
            "expanded/baseWidth",
            "expanded/richMinHeight",
            "expanded/bottomRadius",
        ),
        (Stack, "stack/width", "stack/height", "stack/radius"),
        (LabAlert, "alert/width", "alert/height", "alert/radius"),
        (LabSum, "sum/width", "sum/height", "sum/radius"),
        (LabRead, "read/width", "read/maxHeight", "read/radius"),
        (LabDone, "done/width", "done/height", "done/radius"),
    ] {
        let tokens = if surface.lab() { &lab } else { &ui };
        let value = |path: &str| {
            tokens
                .pointer(&format!("/geometry/{path}"))
                .unwrap()
                .as_f64()
                .unwrap()
        };
        assert_eq!(scene(surface).size(), (value(w), value(h), value(radius)));
    }
    for (key, pair) in [
        ("expand", EXPAND),
        ("height", HEIGHT),
        ("press", PRESS),
        ("peek", PEEK),
        ("morph", MORPH),
        ("collapse", COLLAPSE),
    ] {
        let spring = &ui["motion"]["spring"][key];
        assert_eq!(
            (spring["k"].as_f64().unwrap(), spring["c"].as_f64().unwrap()),
            pair
        );
    }
}

#[test]
fn accessibility_limits_and_short_screens_use_reader_specific_geometry() {
    let mut l = Layout {
        text_scale: 2.25,
        ..scene(Surface::Rich)
    };
    assert_eq!(l.size(), (560., 332., 44.));
    l.surface = Surface::LabDone;
    assert_eq!(l.size(), (385., 53., 26.5));
    l.surface = Surface::LabRead;
    l.height = 320.;
    l.available = 390.;
    assert_eq!(l.size(), (366., 304., 44.));
    let shape = l.target().0;
    assert_eq!((shape.ear, shape.top), (0., 8.));
}

#[test]
fn trajectory_matches_spring_ts_at_60_and_120_hz() {
    // Values captured from spring.ts + geometry.ts, including a post-peak
    // frame. Use exactly i*1000/hz to retain the original dt/substep rounding.
    for (hz, last, w, h, vx, vy, r) in [
        (
            60,
            66,
            374.5631668238698,
            169.7092571935378,
            30.585630853702682,
            5.613787644912134,
            40.06104489976921,
        ),
        (
            120,
            122,
            374.63327202728505,
            169.75097239070786,
            29.905621143986416,
            5.151191336555067,
            40.06253472823957,
        ),
    ] {
        let mut m = Motion::default();
        let rich = scene(Surface::Rich);
        assert!(!m.update(scene(Surface::Idle), 0.).active);
        let initial = m.update(rich, 0.);
        for i in 1..=last {
            let frame = m.update(rich, f64::from(i * 1000) / f64::from(hz));
            assert_eq!(frame.epoch, initial.epoch);
            assert_eq!(frame.sequence, (i + 1) as u64);
            if i == 21 * hz / 60 {
                close(frame.shape.width, w);
                close(frame.shape.height, h);
                close(frame.velocity_x, vx);
                close(frame.velocity_y, vy);
                close(frame.shape.radius, r);
            }
            assert_eq!(frame.active, i < last, "frame {i} at {hz} Hz");
        }
        assert_eq!(m.frame.shape, rich.target().0);
    }
}

#[test]
fn hit_region_and_composite_share_the_same_curves_and_neck() {
    let shape = Shape {
        width: 269.7345234,
        height: 36.214533,
        radius: radius_at(36.214533),
        ear: 10.,
        top: 1.97,
        satellite: 0.613,
        neck: true,
        shift: 33.,
    };
    let paths = shape.paths();
    assert!(paths.neck.is_some() && paths.satellite.is_some());
    assert_eq!(paths.body.bounds().left(), -10.);
    assert_eq!(paths.body.bounds().right(), 279.7345);
    assert_eq!(paths.rim.points()[0].x, 279.7345);
    // geometry.ts shapePolygons sums before horizontal canvas placement.
    assert_eq!(paths.polygons.len(), 3);
    for (points, (len, x, y)) in paths.polygons.iter().zip([
        (101, 13476.726170000004, 2379.7247498920306),
        (64, 18376.461273599998, 832.256),
        (26, 7057.2675004, 338.1039999999999),
    ]) {
        assert_eq!(points.len(), len);
        close(points.iter().map(|p| p[0]).sum(), x);
        close(points.iter().map(|p| p[1]).sum(), y);
    }
    for satellite in [0., 0.02, 0.98, 1.] {
        assert!(Shape { satellite, ..shape }.paths().neck.is_none());
    }
}

#[test]
fn custom_eases_match_original_timeline_values_and_css_uses_the_actual_cubic() {
    for (t, out, input) in [
        (0.10, 0.3964611237778108, 0.018555501381123676),
        (0.25, 0.7671833888913664, 0.09875417757780841),
        (0.40, 0.903282269535868, 0.22329641436103592),
        (0.50, 0.9459984091194589, 0.32501232403411096),
        (0.75, 0.9909456438426163, 0.6301743132605585),
        (0.90, 0.9986634617536478, 0.8439697583594885),
    ] {
        close(easing::enter(t, false), out);
        close(easing::exit(t, false), input);
    }
    close(cubic_bezier(0.5, 0.25, 0., 0.75, 1.), 0.5);
    close(cubic_bezier(1., 0.2, 0.8, 0.2, 1.), 1.);
    let mut badge = Spring::new(0.);
    badge.target = 1.;
    assert!(!badge.press(1000. / 60.));
    close(badge.x, 0.06217556325002263);
}

#[test]
fn interrupted_collapse_holds_for_40ms_and_inherits_momentum() {
    let mut m = Motion::default();
    let compact = scene(Surface::Compact);
    let rich = scene(Surface::Rich);
    m.update(compact, 0.);
    m.update(rich, 0.);
    for i in 1..=9 {
        m.update(rich, 16. * f64::from(i));
    }
    let before = m.frame;
    assert!(before.velocity_x > 0.);
    let back = m.update(compact, 144.);
    assert_ne!(before.epoch, back.epoch);
    assert_eq!(back.shape, before.shape);
    assert_eq!(back.velocity_x, before.velocity_x);
    assert!(!back.interactive);
    assert_eq!(m.update(compact, 183.).shape, before.shape);
    let resumed = m.update(compact, 184.);
    assert!(resumed.shape.width > back.shape.width);
    let reverse = m.update(rich, 184.);
    assert_eq!(reverse.velocity_x, resumed.velocity_x);
    assert_eq!(reverse.content.opacity, 1.);
    assert!(reverse.interactive);
}

#[test]
fn same_size_replacement_exits_then_reveals_and_unlocks() {
    let mut m = Motion::default();
    let a = scene(Surface::Rich);
    let b = Layout { key: 2, ..a };
    m.update(a, 0.);
    m.update(b, 0.);
    let exit = m.update(b, 60.);
    assert_eq!(exit.key, a.key);
    assert!(!exit.interactive);
    close(exit.content.opacity, 1. - 0.32501232403411096);
    let entry = m.update(b, 90.);
    assert!(entry.interactive && entry.settled && entry.active);
    assert_eq!(entry.key, b.key);
    assert_eq!(entry.content.scale, 0.96);
    assert_eq!(entry.content.blur, 12.);
    let stagger = m.update(b, 150.);
    assert!(stagger.stagger(0).opacity > stagger.stagger(1).opacity);
    assert_eq!(stagger.stagger(2).opacity, 0.);
    assert!(!m.update(b, 410.).active);
}

#[test]
fn lab_reveal_never_scales_and_reduction_clears_stagger_and_blur_immediately() {
    let mut m = Motion::default();
    let read = scene(Surface::LabRead);
    m.update(scene(Surface::LabSum), 0.);
    m.update(read, 0.);
    // The timeout queues the first reveal paint, so drive that paint before
    // inspecting the partially staggered rows (the actual rAF cadence).
    for i in 1..=13 {
        m.update(read, f64::from(i) * 16.);
    }
    let visit = m.update(read, 210.);
    assert_eq!(visit.content.scale, 1.);
    assert!(visit.stagger(1).opacity > 0.);
    assert_eq!(visit.stagger(11).opacity, 0.);
    let reduced = Layout {
        reduced: true,
        ..read
    };
    let quiet = m.update(reduced, 210.);
    assert!(quiet.interactive && quiet.settled);
    assert_eq!(quiet.stagger(11).opacity, 1.);
    assert_eq!(quiet.content.blur, 0.);
    assert_eq!(quiet.shadow_alpha, 0.);
    close(m.update(reduced, 226.).content.opacity, 0.);
    close(m.update(reduced, 301.).content.opacity, 0.5);
    assert!(!m.update(reduced, 376.).active);
    let hidden = m.update(
        Layout {
            hidden: true,
            ..read
        },
        400.,
    );
    assert!(!hidden.active && !hidden.interactive);
    assert_eq!(hidden.opacity, 0.);
}

#[test]
fn s0_never_peeks_and_active_peek_does_not_reflow_contents() {
    let mut m = Motion::default();
    for (surface, factor) in [
        (Surface::Idle, 1.),
        (Surface::Compact, 1.05),
        (Surface::LabAlert, 1.045),
    ] {
        let l = Layout {
            peek: true,
            ..scene(surface)
        };
        let f = Motion::default().update(l, 0.);
        close(f.shape.width, f.width * factor);
    }
    let compact = scene(Surface::Compact);
    m.update(compact, 0.);
    let sat = Layout {
        satellite: true,
        ..compact
    };
    m.update(sat, 0.);
    assert!(m.update(sat, 32.).shape.paths().neck.is_some());
    assert!(m.update(sat, 400.).shape.paths().neck.is_none());
    let rest = m.update(sat, 3000.);
    assert_eq!(rest.shape.satellite_geometry(), (286., 36.));
    assert!(!rest.active);
}

#[test]
fn consecutive_drag_retargets_present_a_shift_on_every_paint() {
    let mut motion = Motion::default();
    let alert = scene(Surface::Alert);
    motion.update(alert, 0.);
    let moved = |x| Layout {
        dragging: true,
        shift: x,
        ..alert
    };
    assert_eq!(motion.update(moved(20.), 16.).shape.shift, 0.);
    assert_eq!(motion.update(moved(44.), 32.).shape.shift, 20.);
    assert_eq!(motion.update(moved(65.), 48.).shape.shift, 44.);
    assert_eq!(motion.update(moved(65.), 64.).shape.shift, 65.);
}

#[test]
fn drag_is_clamped_to_fixed_canvas_and_dismissal_fades_for_200ms() {
    let mut m = Motion::default();
    let drag = Layout {
        dragging: true,
        shift: 210.,
        drag_velocity: 0.5,
        canvas_width: 500.,
        ..scene(Surface::Alert)
    };
    let dragged = m.update(drag, 0.);
    assert_eq!(dragged.shape.shift, 48.);
    assert_eq!(dragged.origin(drag.canvas_width), (112., 0.));
    let release = Layout {
        dragging: false,
        dismissing: true,
        ..drag
    };
    m.update(release, 0.);
    assert_eq!(m.update(release, 16.).opacity, 1.);
    close(m.update(release, 32.).opacity, 0.92);
    let half = m.update(release, 116.);
    close(half.opacity, 0.5);
    assert_eq!(half.shadow_alpha, 0.);
    assert!(!half.interactive);
    let end = m.update(release, 200.);
    close(end.opacity, 0.08);
    assert!(!end.active);
    let undo = scene(Surface::Idle);
    close(m.update(undo, 200.).opacity, 0.08);
    close(m.update(undo, 208.).opacity, 0.04);
    close(m.update(undo, 224.).opacity, 0.);
    close(m.update(undo, 240.).opacity, 1.);
}
