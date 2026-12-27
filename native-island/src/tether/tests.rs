use super::*;

fn message(index: usize) -> serde_json::Value {
    let samples: Vec<serde_json::Value> =
        serde_json::from_str(include_str!("../../../shared/source-contract.json")).unwrap();
    let mut item = samples
        .iter()
        .flat_map(|s| s["snapshot"]["activities"].as_array().into_iter().flatten())
        .find(|a| a["scope"] == "clinician" && a["withdrawn"] == false && a.get("labRef").is_none())
        .unwrap()
        .clone();
    item["identity"]["object"] = format!("DEMO-CLOCK-{index}").into();
    item
}

#[test]
fn a_new_badge_cannot_cover_or_steal_the_primary_count() {
    let mut r = Rig::new(1., false);
    let item = message(0);
    r.state.action(Action::Personal("end"));
    r.state.connection = "online";
    r.state.items = vec![item.clone()];
    r.state
        .action(Action::Choose(crate::state::identity_key(&item)));
    r.state.action(Action::Collapse);
    r.settle();
    r.state.items.push(message(1));
    let mut observed = false;
    for _ in 0..80 {
        let output = r.advance(16.);
        let dock = r.scene.tether.dock.unwrap();
        if dock.w < 323.5 {
            assert!(!r.scene.hits.iter().any(|(_, a)| *a == Action::Satellite));
            assert!(r.scene.tether.hit.is_none());
        }
        if dock.w <= 300. {
            // The 16-DIP mark would be centered at the former digit slot.
            // The trailing 9 DIP of the main badge remain clear.
            let edge = (dock.x + 268. - 9.).ceil() as u32;
            let pixels = output.pixmap.as_ref().unwrap();
            for y in 10..26 {
                for x in edge..(dock.x + dock.w).floor() as u32 {
                    assert_eq!(pixels.pixel(x, y).unwrap().red(), 0);
                }
            }
            observed = true;
        }
    }
    assert!(observed);
    assert!(r.scene.hits.iter().any(|(_, a)| *a == Action::Satellite));
    let h = r.scene.tether.hit.unwrap();
    assert!(h.x >= r.scene.tether.dock.unwrap().x + 267.5);
}

#[test]
fn returning_from_below_leaves_the_activity_count_visible() {
    let mut r = Rig::new(1., false);
    r.state.connection = "online";
    r.state.items.push(message(0));
    r.settle();
    r.grab();
    r.send(Event::Move(430., 59.));
    r.settle();
    assert!(r.scene.tether.linked);
    r.send(Event::Up(430., 59.));
    for _ in 0..65 {
        r.advance(1000. / 60.);
        let dock = r.scene.tether.dock.unwrap();
        let clock = r.scene.tether.hit.unwrap();
        // The count is right-aligned in its activity with 12 DIP padding.
        if clock.y < dock.y + dock.h / 2. + 8. {
            assert!(
                clock.x >= dock.x + r.scene.tether.activity_width - 12.,
                "overlap at {clock:?} in {dock:?}"
            );
        }
    }
    assert_eq!(r.scene.tether.status(), 2);
}

#[test]
fn two_units_share_one_silhouette_and_keep_distinct_actions() {
    let mut r = Rig::new(1., true);
    let item = message(0);
    let key = crate::state::identity_key(&item);
    r.state.connection = "online";
    r.state.items.push(item);
    let frame = r.settle();
    assert_eq!(frame.polygons.len(), 1);
    assert_eq!(r.scene.frame.shape.width, 356.);
    assert!(r
        .scene
        .hits
        .iter()
        .any(|(_, a)| *a == Action::Choose(key.clone())));
    assert!(r
        .scene
        .hits
        .iter()
        .any(|(_, a)| *a == Action::Choose("timer".into())));
    let deadline = r.state.timer.deadline;
    r.grab();
    r.send(Event::Move(478., 63.));
    r.advance(16.);
    r.send(Event::Up(465., 268.));
    let second = r.settle();
    assert!(second.companion.is_some());
    assert_eq!(r.scene.frame.shape.width, 268.);
    assert_eq!(r.state.selected.as_deref(), Some("timer"));
    r.send(Event::ReturnUnit);
    assert!(r.settle().companion.is_none());
    assert_eq!(r.scene.frame.shape.width, 356.);
    r.grab();
    r.send(Event::Up(486., 18.));
    assert_eq!(r.state.surface(), "rich");
    assert_eq!(r.state.timer.deadline, deadline);
    assert!(r.state.effects.is_empty());
}

#[test]
fn popup_is_hidden_for_the_reader_and_never_carries_an_activity_after_revocation() {
    let mut r = Rig::new(1., true);
    r.state.action(Action::Personal("end"));
    r.state.connection = "online";
    let item = message(0);
    let id = crate::state::identity_key(&item);
    r.state.items = vec![item, message(1)];
    r.state.action(Action::Choose(id));
    r.state.action(Action::Collapse);
    r.settle();
    r.grab();
    r.send(Event::Up(1060., 301.));
    assert!(r.settle().companion.is_some());
    r.grab();
    let presentation = crate::content_revision(&r.state);
    let pressed = crate::hit_revision(&r.state, &r.env, presentation);
    r.state.items[1] = message(2);
    assert_eq!(presentation, crate::content_revision(&r.state));
    assert_ne!(pressed, crate::hit_revision(&r.state, &r.env, presentation));
    assert!(!r
        .scene
        .tether
        .event(&mut r.state, Event::Up(1060., 301.), &r.env));
    assert_eq!(r.state.surface(), "compact");
    assert!(r.settle().companion.is_none());
    r.grab();
    r.send(Event::Up(1060., 301.));
    assert!(r.settle().companion.is_some());
    r.state.settings["privacy"] = true.into();
    r.state.epoch += 1;
    assert!(r.settle().companion.is_none());
    assert!(r.scene.tether.parked.is_none());
    assert!(r.scene.tether.hit.is_none());
    assert_eq!(r.state.surface(), "compact");
    assert!(r.state.effects.is_empty());
}

struct Rig {
    state: State,
    scene: crate::scene::Scene,
    env: Env,
}

impl Rig {
    fn new(scale: f64, reduced: bool) -> Self {
        let mut state = State::default();
        state.reduced = reduced;
        state.action(Action::Expand);
        state.action(Action::Personal("start"));
        state.action(Action::Collapse);
        let mut rig = Self {
            state,
            scene: crate::scene::Scene::default(),
            env: Env {
                width: (704. * scale).round() as u32,
                height: (622. * scale).round() as u32,
                work: Some((-608., 1312.)),
                available: 1920.,
                available_height: 1040.,
                fusion: true,
                scale,
                ..Default::default()
            },
        };
        rig.advance(16.);
        rig
    }
    fn advance(&mut self, ms: f64) -> crate::window::Frame {
        self.env.now += ms;
        let env = &self.env;
        let s = &self.state;
        self.scene.paint(
            s,
            env,
            Layout {
                key: crate::content_revision(s),
                surface: crate::surface(s),
                canvas_width: env.width as f64 / env.scale,
                satellite: s.satellite(),
                reduced: s.reduced,
                ..Layout::default()
            },
            crate::draw::Ink {
                now: env.now,
                ..Default::default()
            },
        )
    }
    fn send(&mut self, event: Event) {
        assert!(
            self.scene.tether.event(&mut self.state, event, &self.env),
            "lost {event:?}"
        );
    }
    fn settle(&mut self) -> crate::window::Frame {
        for _ in 0..200 {
            let frame = self.advance(16.);
            if frame.next_ms.is_none() {
                return frame;
            }
        }
        panic!("the unit still requests frames");
    }
    fn grab(&mut self) {
        let (x, y) = centre(self.scene.tether.hit.unwrap());
        self.send(Event::Down(x, y));
    }
}

#[test]
fn a_single_click_is_still_a_click_and_escape_restores_the_notch() {
    let mut r = Rig::new(1., false);
    r.grab();
    r.send(Event::Move(355., 20.));
    r.send(Event::Up(355., 20.));
    assert_eq!(r.state.surface(), "rich");
    r.state.action(Action::Collapse);
    r.settle();
    r.grab();
    r.send(Event::Move(356., 18.));
    assert!(r.scene.tether.dragging());
    r.send(Event::Move(40., 700.));
    assert!(r.settle().companion.is_some());
    r.send(Event::Key(0x1b, false));
    assert!(r.settle().companion.is_none());
    assert_eq!(r.scene.tether.status(), 2);
    assert_eq!(r.scene.frame.surface, Surface::Compact);
    assert_eq!(r.state.timer.status, "running");
}

#[test]
fn park_off_canvas_interrupt_then_merge_in_full_and_reduced_motion() {
    for (scale, reduced) in [(1., false), (1.25, true), (2.25, true)] {
        let mut r = Rig::new(scale, reduced);
        let deadline = r.state.timer.deadline;
        r.grab();
        r.send(Event::Move(-320., 670.));
        r.send(Event::Up(-320., 670.));
        let parked = r.settle();
        let target = parked.companion.unwrap();
        assert_eq!(target.frame.polygons.len(), 1);
        assert!(target.origin.0 < 0 && target.origin.1 > (620. * scale) as i32);
        assert_eq!(r.scene.tether.status(), 5);
        assert_eq!(r.scene.frame.surface, Surface::Idle);
        assert_eq!(parked.polygons.len(), 1);
        let original = r.scene.tether.hit.unwrap();
        r.grab();
        r.send(Event::Move(462., 22.));
        r.advance(16.);
        r.send(Event::Cancel);
        r.settle();
        assert_eq!(r.scene.tether.hit.unwrap(), original);
        r.grab();
        r.send(Event::Move(352., 55.));
        let near = r.settle();
        assert_eq!(r.scene.tether.status(), 3);
        assert!(near.companion.is_none());
        assert_eq!(near.polygons.len(), if reduced { 2 } else { 4 });
        r.send(Event::Up(352., 55.));
        let joined = r.settle();
        assert_eq!(r.scene.tether.status(), 2);
        assert_eq!(joined.polygons.len(), 1);
        assert!(joined.companion.is_none());
        assert_eq!(r.scene.frame.surface, Surface::Compact);
        assert_eq!(r.state.timer.deadline, deadline);
        assert!(r.state.effects.is_empty());
    }
}

#[test]
fn placement_is_bounded_and_retired_with_the_timer() {
    let mut r = Rig::new(1., true);
    r.grab();
    r.send(Event::Up(-2700., 3000.));
    r.settle();
    let b = r.scene.tether.hit.unwrap();
    assert_eq!(b.x, -600.);
    assert_eq!(b.y + b.h, 1032.);
    r.state.action(Action::Personal("end"));
    let frame = r.settle();
    assert!(frame.companion.is_none());
    assert!(r.scene.tether.parked.is_none());
    assert_eq!(r.scene.tether.status(), 1);
}

#[test]
fn pickup_and_drop_use_different_limits() {
    assert!(!connected(false, 6.51));
    assert!(connected(false, 6.5));
    assert!(connected(true, 11.999));
    assert!(!connected(true, 12.));
}

#[test]
fn bridge_tracks_all_three_approach_directions() {
    let a = Rect::new(200., 0., 268., 36.);
    for (cx, cy) in [(150., 18.), (518., 18.), (334., 60.)] {
        let b = centered((cx, cy), (88., 36.));
        assert_eq!(bridge::gap(a, b), 6.);
        for path in bridge::contours(a, b, 24.) {
            assert!((3..=512).contains(&path.len()));
            assert!(path.iter().all(|p| p[0].is_finite() && p[1] >= 0.));
        }
        assert_eq!(bridge::contours(a, b, 24.).len(), 2);
        assert!(bridge::contours(a, b, 0.).is_empty());
    }
}
