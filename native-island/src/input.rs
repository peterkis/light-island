use crate::{
    draw::Ink,
    motion::{Layout, Surface},
    scene::Scene,
    state::{Action, State},
    window::Event,
};

#[derive(Default)]
struct Contact {
    action: Option<Action>,
    start: (f64, f64),
    last: (f64, f64),
    moved: bool,
    gesture: bool,
}
#[derive(Default)]
pub struct Input {
    revision: Option<u64>,
    pointer_mode: bool,
    menu: bool,
    keyboard_press: Option<Action>,
    contact: Option<Contact>,
    inside: bool,
    peek: bool,
    enter: Option<f64>,
    leave: Option<f64>,
    long: Option<f64>,
    dismiss: Option<f64>,
    shift: f64,
    velocity: f64,
    dragging: bool,
    scroll: f64,
    focus: Option<Action>,
    hover: Option<Action>,
    surface: Surface,
}

fn hit(scene: &Scene, x: f64, y: f64) -> Option<Action> {
    scene
        .hits
        .iter()
        .rev()
        .find(|(r, _)| r.contains(x, y))
        .map(|(_, a)| a.clone())
}
fn peekable(s: &State) -> bool {
    !s.reduced && (s.surface() == "compact" || s.lab.stage == "alert")
}
fn due(time: &mut Option<f64>, now: f64) -> bool {
    if time.is_some_and(|t| t <= now) {
        *time = None;
        true
    } else {
        false
    }
}

impl Input {
    // Network and pointer events may be in the same Win32 batch. A stable
    // surface and identical button action do not imply the same source object.
    pub fn bind(&mut self, scene: &mut Scene, revision: u64) {
        if self.revision.replace(revision) != Some(revision) {
            self.cancel();
            self.focus = None;
            self.hover = None;
            self.scroll = 0.;
            scene.hits.clear();
        }
    }
    pub fn next_ms(&self, now: f64) -> Option<f64> {
        [self.enter, self.leave, self.long, self.dismiss]
            .into_iter()
            .flatten()
            .reduce(f64::min)
            .map(|at| (at - now).max(1.))
    }
    pub fn apply(&self, layout: &mut Layout, now: f64) -> Ink {
        layout.peek = self.peek;
        layout.pressed = self.long.is_some();
        layout.dragging = self.dragging;
        layout.shift = self.shift;
        layout.drag_velocity = self.velocity;
        layout.dismissing = self.dismiss.is_some();
        Ink {
            keyboard: !self.pointer_mode,
            menu: self.menu,
            now,
            hover: self.hover.clone(),
            pressed: self
                .contact
                .as_ref()
                .filter(|p| !p.moved)
                .and_then(|p| p.action.clone())
                .or_else(|| self.keyboard_press.clone()),
            focus: self.focus.clone(),
            scroll: self.scroll,
        }
    }
    pub fn sync(&mut self, surface: Surface, s: &State, scene: &Scene) {
        if self.surface != surface {
            self.surface = surface;
            self.cancel();
            self.focus = None;
            self.hover = None;
            self.scroll = 0.;
        }
        if s.panel != "settings" {
            self.menu = false;
        }
        if !peekable(s) {
            self.enter = None;
            self.peek = false;
        }
        self.scroll = self.scroll.clamp(0., scene.scroll_max.max(0.));
        let menu_switch = self.menu
            != scene
                .hits
                .iter()
                .any(|(_, a)| matches!(a, Action::Motion(_)));
        if !menu_switch
            && self.focus.is_some()
            && !scene
                .hits
                .iter()
                .any(|(_, a)| Some(a) == self.focus.as_ref())
        {
            self.focus = None;
        }
    }
    fn activate(&mut self, s: &mut State, action: Action) {
        self.menu = action == Action::MotionMenu;
        if self.menu {
            self.focus = Some(Action::Motion(s.motion_preference));
        } else {
            if matches!(action, Action::Motion(_)) {
                self.focus = Some(Action::MotionMenu);
            }
            s.action(action);
        }
    }
    fn cancel(&mut self) {
        self.menu = false;
        self.keyboard_press = None;
        self.contact = None;
        self.long = None;
        self.shift = 0.;
        self.dragging = false;
        self.velocity = 0.;
        self.dismiss = None;
    }
    /// The pill owns the contact. In particular it must never arm long
    /// press, cycle an activity, or swipe away a notification on release.
    pub fn grab(&mut self, s: &mut State) {
        self.cancel();
        self.pointer_mode = true;
        self.focus = None;
        self.hover = None;
        self.inside = false;
        self.enter = None;
        self.leave = None;
        self.peek = false;
        s.action(Action::Hover(false));
    }
    pub fn tick(&mut self, s: &mut State, now: f64) {
        if due(&mut self.enter, now) {
            self.peek = peekable(s);
        }
        if due(&mut self.leave, now) {
            self.peek = false;
            s.action(Action::Hover(false));
        }
        if due(&mut self.long, now) {
            self.contact = None;
            s.action(Action::Expand);
        }
        if due(&mut self.dismiss, now) {
            if s.surface() == "alert" {
                s.action(Action::Dismiss);
            }
            self.cancel();
        }
    }
    pub fn event(&mut self, s: &mut State, scene: &Scene, event: Event, now: f64) {
        use Action::*;
        match event {
            Event::Wake | Event::ReturnUnit | Event::Business(_) => {}
            Event::Open => s.action(Expand),
            Event::Outside => {
                self.cancel();
                if s.view == "expanded" {
                    s.action(Collapse);
                }
            }
            Event::Cancel => self.cancel(),
            Event::Focus(v) => {
                s.action(Focus(v));
                if !v {
                    self.cancel();
                    self.focus = None;
                    if s.lab.stage == "read" {
                        s.action(Mask);
                    }
                }
            }
            Event::Context(x, y) => {
                self.cancel();
                self.hover = hit(scene, x, y);
                s.action(Settings);
            }
            Event::Leave => {
                self.inside = false;
                self.hover = None;
                self.enter = None;
                self.long = None;
                self.leave = Some(now + 80.);
            }
            Event::Move(x, y) if self.contact.is_none() && scene.tether.floating_hit(x, y) => {
                self.inside = false;
                self.enter = None;
                self.leave = None;
                self.peek = false;
                self.hover = hit(scene, x, y);
                s.action(Hover(false));
            }
            Event::Move(x, y) => {
                if !self.inside {
                    self.inside = true;
                    self.leave = None;
                    s.action(Hover(true));
                    if peekable(s) {
                        self.enter = Some(now + 120.);
                    }
                }
                self.hover = hit(scene, x, y);
                s.action(Touch);
                if let Some(p) = &mut self.contact {
                    let (dx, dy) = (x - p.start.0, y - p.start.1);
                    if dx.hypot(dy) > 8. {
                        p.moved = true;
                        self.long = None;
                    }
                    if p.gesture && p.moved && s.surface() == "alert" && dx.abs() > dy.abs() {
                        self.velocity = (x - p.last.0) / (now - p.last.1).max(1.);
                        self.shift = dx;
                        self.dragging = true;
                    }
                    p.last = (x, now);
                }
            }
            Event::Down(x, y) if self.dismiss.is_none() => {
                self.pointer_mode = true;
                s.action(Touch);
                self.focus = None;
                let action = hit(scene, x, y);
                if self.menu && action.is_none() {
                    self.menu = false;
                    return;
                }
                let gesture = s.lab.stage == "idle"
                    && matches!(action, None | Some(Expand | OpenSource | Satellite));
                self.contact = Some(Contact {
                    action,
                    start: (x, y),
                    last: (x, now),
                    gesture,
                    moved: false,
                });
                if gesture && s.view != "expanded" {
                    self.long = Some(now + 350.);
                }
            }
            Event::Down(..) => {}
            Event::Up(x, y) => {
                self.long = None;
                let Some(p) = self.contact.take() else { return };
                let (dx, dy) = (x - p.start.0, y - p.start.1);
                if now - p.last.1 > 100. {
                    self.velocity = 0.;
                }
                self.dragging = false;
                self.shift = 0.;
                if p.gesture && s.surface() == "alert" && dx.abs() > dy.abs() && dx.abs() > 8. {
                    if dx.abs() >= scene.frame.shape.width * 0.4
                        || (dx.abs() >= 40. && self.velocity.abs() >= 0.6)
                    {
                        if s.reduced {
                            s.action(Dismiss);
                        } else {
                            self.shift = dx.signum() * 128.;
                            self.dismiss = Some(now + 200.);
                        }
                    }
                } else if p.gesture && dy < -8. && s.view == "expanded" && s.panel == "none" {
                    s.action(Collapse);
                } else if p.gesture && dx.abs() > 40. {
                    s.action(Cycle(if dx < 0. { 1 } else { -1 }));
                } else if !p.moved && p.action == hit(scene, x, y) {
                    if let Some(action) = p.action {
                        self.activate(s, action);
                    } else if s.lab.stage == "idle" && s.view != "expanded" {
                        s.action(Expand);
                    }
                }
            }
            Event::KeyUp(key) => {
                if matches!(key, 0x0d | 0x20) {
                    if let Some(a) = self.keyboard_press.take() {
                        if key == 0x20 && self.focus.as_ref() == Some(&a) {
                            self.activate(s, a);
                        }
                    }
                }
            }
            Event::Wheel(_) if self.menu => {}
            Event::Wheel(delta) => {
                s.action(Touch);
                self.scroll = (self.scroll + delta).clamp(0., scene.scroll_max.max(0.));
            }
            Event::Key(key, shift) => {
                self.pointer_mode = false;
                s.action(Touch);
                match key {
                    0x1b if self.menu => {
                        self.menu = false;
                        self.focus = Some(MotionMenu);
                    }
                    0x1b => s.action(Escape),
                    0x0d | 0x20 => {
                        if let Some(a) = self.focus.clone() {
                            self.keyboard_press = Some(a.clone());
                            if key == 0x0d {
                                self.activate(s, a);
                            }
                        } else if !self.menu {
                            s.action(Expand);
                        }
                    }
                    0x25..=0x28 if self.menu => {
                        let choices = ["system", "full", "reduced"];
                        let current = choices
                            .iter()
                            .position(|v| self.focus == Some(Motion(v)))
                            .unwrap_or_default();
                        self.focus = Some(Motion(
                            choices[(current + if key <= 0x26 { 2 } else { 1 }) % 3],
                        ));
                    }
                    0x25 => s.action(Cycle(-1)),
                    0x27 => s.action(Cycle(1)),
                    0x26 | 0x28 | 0x21 | 0x22 => {
                        let step = if key <= 0x22 { 160. } else { 40. };
                        self.scroll = (self.scroll
                            + if key == 0x26 || key == 0x21 {
                                -step
                            } else {
                                step
                            })
                        .clamp(0., scene.scroll_max.max(0.));
                    }
                    9 if !scene.hits.is_empty() => {
                        let n = scene.hits.len();
                        let old = scene
                            .hits
                            .iter()
                            .position(|(_, a)| Some(a) == self.focus.as_ref());
                        let next = if shift {
                            (old.unwrap_or(0) + n - 1) % n
                        } else {
                            (old.unwrap_or(n - 1) + 1) % n
                        };
                        self.focus = Some(scene.hits[next].1.clone());
                    }
                    _ => {}
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn keyboard_selects_motion_without_cycling_the_underlying_activity() {
        let mut s = State::default();
        s.action(Action::Settings);
        let mut i = Input {
            surface: Surface::Stack,
            focus: Some(Action::MotionMenu),
            ..Default::default()
        };
        let scene = Scene::default();
        i.event(&mut s, &scene, Event::Key(13, false), 0.);
        assert!(i.menu);
        assert_eq!(s.motion_preference, "system");
        i.sync(Surface::Stack, &s, &scene);
        i.event(&mut s, &scene, Event::Key(40, false), 30.);
        i.event(&mut s, &scene, Event::Key(13, false), 40.);
        assert!(!i.menu);
        assert_eq!(s.motion_preference, "full");
        assert_eq!(s.panel, "settings");
    }
    #[test]
    fn object_replacement_drops_held_buttons_even_if_the_hit_rect_is_unchanged() {
        let mut scene = Scene::default();
        let mut state = State::default();
        let mut input = Input::default();
        let button = (
            crate::draw::Rect::new(0., 0., 96., 32.),
            Action::Personal("start"),
        );
        input.bind(&mut scene, 7);
        scene.hits.push(button.clone());
        input.event(&mut state, &scene, Event::Down(24., 12.), 0.);
        input.bind(&mut scene, 8);
        assert!(scene.hits.is_empty());
        scene.hits.push(button);
        input.event(&mut state, &scene, Event::Up(24., 12.), 250.);
        assert_eq!(state.timer.status, "idle");
        input.event(&mut state, &scene, Event::Key(9, false), 260.);
        input.event(&mut state, &scene, Event::Key(32, false), 270.);
        input.bind(&mut scene, 9);
        input.event(&mut state, &scene, Event::KeyUp(32), 280.);
        assert_eq!(state.timer.status, "idle");
    }
    #[test]
    fn empty_hover_never_arms_peek() {
        let mut s = State::default();
        s.reduced = false;
        let mut i = Input::default();
        i.event(&mut s, &Scene::default(), Event::Move(1., 1.), 0.);
        assert_eq!(i.next_ms(0.), None);
    }
    #[test]
    fn leaving_before_peek_cancels_it_and_reentry_supersedes_leave() {
        let mut s = State::default();
        s.reduced = false;
        s.view = "compact";
        let mut i = Input::default();
        let scene = Scene::default();
        i.event(&mut s, &scene, Event::Move(3., 3.), 0.);
        i.event(&mut s, &scene, Event::Leave, 110.);
        i.event(&mut s, &scene, Event::Move(2., 3.), 150.);
        i.tick(&mut s, 200.);
        assert!(s.hovered && !i.peek);
        i.tick(&mut s, 270.);
        assert!(i.peek);
    }
}
