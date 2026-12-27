//! Clinical desktop viewer. Its queue is a read-only mirror; presentation,
//! timers, reading sessions and requests belong to this window alone.
mod catalog;
mod contract;
mod events;
#[cfg(feature = "qa")]
mod fixture;
mod reader;
#[cfg(test)]
mod tests;

pub(crate) use catalog::ReportScope;
pub use reader::Lab;
use reader::Pending;
use serde_json::{json, Value};
use std::collections::HashMap;

const LIMIT: usize = 20;
const FOCUS_MS: f64 = 1_500_000.0;
const STALE_MS: f64 = 1_800_000.0;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Action {
    Expand,
    Collapse,
    Dismiss,
    Stack,
    Settings,
    Details,
    Back,
    Escape,
    Undo,
    Choose(String),
    Cycle(i32),
    Satellite,
    Personal(&'static str),
    Hover(bool),
    Focus(bool),
    Settled,
    OpenSource,
    CloseSource,
    Refresh,
    Follow,
    Mute,
    Toggle(&'static str),
    Quiet(u64),
    MotionMenu,
    Motion(&'static str),
    Load,
    Read,
    Burn,
    Mask,
    Reveal,
    Touch,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Effect {
    Send(Value),
    Capture(bool),
    OpenSource,
    CloseSource,
    MotionPreference(&'static str),
}

#[derive(Clone)]
pub struct Timer {
    pub status: &'static str,
    pub duration: f64,
    pub remaining: f64,
    pub deadline: Option<f64>,
    announced: bool,
}

impl Default for Timer {
    fn default() -> Self {
        Self {
            status: "idle",
            duration: FOCUS_MS,
            remaining: FOCUS_MS,
            deadline: None,
            announced: false,
        }
    }
}

#[derive(Clone)]
pub struct State {
    pub settings: Value,
    pub connection: &'static str,
    pub view: &'static str,
    pub reason: &'static str,
    pub panel: &'static str,
    pub route: &'static str,
    pub motion_preference: &'static str,
    pub reduced: bool,
    pub hovered: bool,
    pub focus_within: bool,
    pub items: Vec<Value>,
    pub overflow: usize,
    pub selected: Option<String>,
    selected_row: Option<usize>,
    pub timer: Timer,
    pub lab: Lab,
    pub source: Option<Value>,
    pub source_report: Option<Value>,
    pub source_error: &'static str,
    /// Discard all cached outgoing layers when this changes, including during
    /// transitions that happen to target the same surface.
    pub epoch: u64,
    pub effects: Vec<Effect>,
    now: f64,
    wall: f64,
    session: Option<String>,
    synchronized: bool,
    request: Option<Pending>,
    preview_left: f64,
    readable: bool,
    pending: usize,
    previews: HashMap<String, f64>,
    muted_sources: Vec<String>,
    unfollowed: Vec<String>,
    opened: Vec<String>,
    dismissed: Vec<String>,
    undo: Option<(String, f64)>,
    quiet_until: Option<f64>,
}

impl Default for State {
    fn default() -> Self {
        Self {
            settings: json!({"privacy":false,"role":"clinician","locked":false,"fullscreen":false,
                "reduced":false,"textScale":1,"connectivity":"fresh","routeFault":"none","quiet":false,
                "dock":"notch","compactText":false,"backgroundDark":false,"hideIdle":false,"autoPreview":true}),
            connection: "connecting",
            view: "idle",
            reason: "explicit",
            panel: "none",
            route: "idle",
            motion_preference: "system",
            reduced: true,
            hovered: false,
            focus_within: false,
            items: vec![],
            overflow: 0,
            selected: None,
            selected_row: None,
            timer: Timer::default(),
            lab: Lab::default(),
            source: None,
            source_report: None,
            source_error: "",
            epoch: 0,
            effects: vec![],
            now: 0.0,
            wall: 0.0,
            session: None,
            synchronized: false,
            request: None,
            preview_left: 0.0,
            readable: false,
            pending: 0,
            previews: HashMap::new(),
            muted_sources: vec![],
            unfollowed: vec![],
            opened: vec![],
            dismissed: vec![],
            undo: None,
            quiet_until: None,
        }
    }
}

pub fn identity_key(a: &Value) -> String {
    let id = &a["identity"];
    json!([id["source"], id["campus"], id["encounter"], id["object"]]).to_string()
}
fn version_key(a: &Value) -> String {
    format!("{}@{}", identity_key(a), a["version"])
}
fn same_revision(a: &Value, b: &Value) -> bool {
    [
        "identity",
        "version",
        "withdrawn",
        "scope",
        "scenario",
        "routeKind",
        "labRef",
    ]
    .iter()
    .all(|k| a[k] == b[k])
}
fn remember(list: &mut Vec<String>, item: String) {
    list.retain(|s| *s != item);
    if list.len() >= LIMIT {
        list.remove(0);
    }
    list.push(item);
}
fn toggle(list: &mut Vec<String>, item: String) {
    if list.contains(&item) {
        list.retain(|s| *s != item);
    } else {
        remember(list, item);
    }
}
fn important(a: &Value) -> bool {
    a["priority"] == "important"
}
pub(crate) fn can_view(a: &Value, settings: &Value) -> bool {
    !a["withdrawn"].as_bool().unwrap_or(true)
        && settings["privacy"] == false
        && settings["locked"] == false
        && settings["fullscreen"] == false
        && (a["scope"] == settings["role"]
            || (a["scope"] == "logistics" && settings["role"] == "clinician"))
}

impl State {
    // Recompute at mirror/selection changes. A frame can query the primary
    // many times; serializing every candidate identity while painting is wasteful.
    fn refresh_selection(&mut self) {
        self.selected_row = self
            .selected
            .as_deref()
            .filter(|id| *id != "timer")
            .and_then(|id| self.items.iter().position(|a| identity_key(a) == id));
    }
    fn select(&mut self, key: Option<String>) {
        self.selected = key;
        self.refresh_selection();
    }
    pub fn primary(&self) -> Option<&Value> {
        self.items.get(self.selected_row?)
    }
    pub fn ordered(&self) -> Vec<&Value> {
        let mut items: Vec<_> = self.items.iter().collect();
        items.sort_by(|a, b| {
            important(b).cmp(&important(a)).then_with(|| {
                b["sourceAt"]
                    .as_f64()
                    .unwrap_or_default()
                    .total_cmp(&a["sourceAt"].as_f64().unwrap_or_default())
            })
        });
        items
    }
    pub fn undo(&self) -> bool {
        self.undo.is_some()
    }
    pub fn muted(&self) -> bool {
        self.primary().is_some_and(|a| {
            self.muted_sources
                .iter()
                .any(|s| a["identity"]["source"] == *s)
        })
    }
    pub fn followed(&self) -> bool {
        self.selected
            .as_ref()
            .is_none_or(|key| !self.unfollowed.contains(key))
    }
    pub fn opened(&self) -> bool {
        self.primary()
            .is_some_and(|a| self.opened.contains(&version_key(a)))
    }
    pub fn blocked(&self) -> bool {
        self.primary().is_some()
            && (self.settings["privacy"] == true || self.settings["role"] == "none")
    }
    pub fn unavailable(&self) -> bool {
        self.primary()
            .is_some_and(|a| self.connection != "online" || !can_view(a, &self.settings))
    }
    pub fn hidden(&self) -> bool {
        (self.primary().is_some()
            && (self.settings["locked"] == true || self.settings["fullscreen"] == true))
            || (self.settings["hideIdle"] == true && self.view == "idle" && !self.undo())
    }
    fn fresh_through(activity: &Value) -> Option<f64> {
        activity["syncedAt"]
            .as_f64()
            .filter(|&t| t > 0.0)
            .map(|t| t + STALE_MS)
    }
    fn stale_activity(&self, activity: &Value) -> bool {
        self.connection != "online"
            || self.settings["connectivity"] != "fresh"
            || Self::fresh_through(activity).is_some_and(|at| self.wall > at)
    }
    fn freshness_wake(&self, activity: &Value) -> Option<f64> {
        Self::fresh_through(activity)
            .filter(|&at| self.wall <= at)
            .map(|at| at + 1.0 - self.wall)
    }
    pub fn stale(&self) -> bool {
        self.primary().is_some_and(|a| self.stale_activity(a))
    }
    pub fn timer_secondary(&self) -> bool {
        self.primary().is_some() && self.timer.status != "idle"
    }
    fn secondary(&self) -> Option<String> {
        if self.timer_secondary() {
            return Some("timer".into());
        }
        self.ordered()
            .into_iter()
            .find(|a| {
                Some(identity_key(a)) != self.selected
                    && can_view(a, &self.settings)
                    && !self.dismissed.contains(&version_key(a))
            })
            .map(identity_key)
    }
    pub fn satellite(&self) -> bool {
        self.lab.stage == "idle"
            && self.view == "compact"
            && !self.blocked()
            && self.secondary().is_some()
    }
    /// With the clock selected and another compact activity available,
    /// keep that activity to the left of the detachable clock. The selection
    /// used by the reader, source mirror and keyboard does not change.
    pub fn compact_peer(&self) -> Option<Self> {
        if self.primary().is_some() || self.timer.status == "idle" || !self.satellite() {
            return None;
        }
        let id = self.secondary()?;
        let mut peer = self.presentation();
        peer.select(Some(id));
        peer.primary()?;
        Some(peer)
    }
    /// Never transfer an in-flight click to a different secondary item.
    pub fn dock_revision(&self) -> u64 {
        use std::hash::{DefaultHasher, Hash, Hasher};
        let mut key = DefaultHasher::new();
        self.epoch.hash(&mut key);
        self.selected.hash(&mut key);
        (self.timer.status != "idle").hash(&mut key);
        if let Some(a) = self.primary() {
            a["version"].hash(&mut key);
        }
        if self.items.len() > usize::from(self.primary().is_some()) {
            if let Some(id) = self.secondary() {
                id.hash(&mut key);
                if let Some(item) = self.items.iter().find(|a| identity_key(a) == id) {
                    item["version"].hash(&mut key);
                }
            }
        }
        key.finish()
    }
    pub fn surface(&self) -> &'static str {
        match self.lab.stage {
            "alert" => "alert",
            "sum" => "lab-sum",
            "read" | "burn" => "lab-read",
            "done" => "lab-done",
            _ if self.view != "expanded" => self.view,
            _ if self.panel != "none" => "stack",
            _ if self.reason == "preview" => "alert",
            _ => "rich",
        }
    }
    pub fn key(&self) -> String {
        let item = match self.primary() {
            None => "timer".into(),
            Some(_) if self.unavailable() => "protected".into(),
            Some(a) => version_key(a),
        };
        format!(
            "{}:{item}:{}:{}:{}:{}:{}",
            self.surface(),
            self.blocked(),
            self.settings["role"],
            self.panel,
            self.stale(),
            if self.lab.stage == "idle" {
                0
            } else {
                self.lab.session
            }
        )
    }

    fn compact(&mut self) {
        self.panel = "none";
        self.reason = "explicit";
        self.view = if self.timer.status != "idle"
            || self
                .items
                .iter()
                .any(|a| !self.dismissed.contains(&version_key(a)))
        {
            "compact"
        } else {
            "idle"
        };
    }
    fn collapse(&mut self) {
        if self.lab.protected() {
            self.mask();
            return;
        }
        self.cancel_request();
        self.close_lab();
        self.compact();
    }
    fn choose(&mut self, id: String, preview: bool) {
        if self.lab.protected()
            || (id != "timer" && !self.items.iter().any(|a| identity_key(a) == id))
        {
            return;
        }
        self.cancel_request();
        self.close_lab();
        self.select(Some(id));
        self.view = "expanded";
        self.reason = if preview { "preview" } else { "explicit" };
        self.readable = false;
        self.panel = "none";
        self.pending = 0;
        if let Some(a) = self.primary() {
            let len = ["title", "body"]
                .iter()
                .map(|key| a[key].as_str().unwrap_or_default().chars().count())
                .sum::<usize>();
            let lab = a.get("labRef").is_some() && !self.unavailable() && !self.stale();
            self.preview_left = (len as f64 / 15.0).clamp(4.0, 8.0) * 1000.0;
            if lab {
                self.start_lab(preview);
            }
        }
    }
    fn expand(&mut self) {
        let selected = self.selected.clone().unwrap_or_else(|| {
            if self.timer.status == "idle" {
                if let Some(item) = self.items.first() {
                    return identity_key(item);
                }
            }
            "timer".into()
        });
        self.choose(selected, false);
    }
    fn cycle(&mut self, direction: i32) {
        let mut ids = Vec::new();
        if self.timer.status != "idle" {
            ids.push("timer".into());
        }
        ids.extend(self.ordered().into_iter().map(identity_key));
        if ids.len() < 2 {
            return;
        }
        let current = ids
            .iter()
            .position(|id| Some(id) == self.selected.as_ref())
            .unwrap_or_default();
        let next = (current as i64 + i64::from(direction)).rem_euclid(ids.len() as i64) as usize;
        self.choose(ids.swap_remove(next), false);
    }
    fn dismiss(&mut self) {
        if self.reason != "preview"
            || self.primary().is_none_or(important)
            || self.lab.stage != "idle"
        {
            self.collapse();
            return;
        }
        if let Some(a) = self.primary() {
            let key = version_key(a);
            remember(&mut self.dismissed, key.clone());
            self.undo = Some((key, self.now + 4000.0));
            self.cancel_request();
            self.reason = "explicit";
            self.view = "idle";
            self.hovered = false;
            self.focus_within = false;
        }
    }
    fn personal(&mut self, command: &str, duration: f64) {
        let t = &mut self.timer;
        match command {
            "start" => {
                *t = Timer {
                    status: "running",
                    duration,
                    remaining: duration,
                    deadline: Some(self.wall + duration),
                    announced: false,
                }
            }
            "end" => *t = Timer::default(),
            "pause" if t.status == "running" => {
                t.status = "paused";
                t.deadline = None;
            }
            "resume" if t.status == "paused" => {
                t.status = "running";
                t.deadline = Some(self.wall + t.remaining);
            }
            _ => {}
        }
    }
    fn toggle_setting(&mut self, key: &str) {
        match key {
            "dock" => {
                self.settings[key] = json!(if self.settings[key] == "notch" {
                    "floating"
                } else {
                    "notch"
                })
            }
            "compactText" | "backgroundDark" | "hideIdle" | "autoPreview" | "reduced" | "quiet" => {
                self.settings[key] = json!(self.settings[key] != true);
                if key == "quiet" {
                    self.quiet_until = None;
                }
            }
            _ => {}
        }
    }

    pub fn action(&mut self, action: Action) {
        use Action::*;
        let preview_running = self.preview_running();
        match action {
            Expand if self.lab.stage == "idle" => self.expand(),
            Expand if self.lab.stage == "alert" => self.load_lab(),
            Collapse => self.collapse(),
            Dismiss => self.dismiss(),
            Stack | Settings | Details if self.lab.stage == "idle" => {
                if self.selected.is_none() {
                    self.select(Some("timer".into()));
                }
                self.view = "expanded";
                self.reason = "explicit";
                self.panel = if action == Stack {
                    "activities"
                } else if action == Settings {
                    "settings"
                } else {
                    "details"
                };
            }
            Escape if self.lab.stage == "read" => self.burn(),
            Escape if self.panel == "none" => self.collapse(),
            Back | Escape => self.panel = "none",
            Undo => {
                if let Some((key, until)) = self.undo.take() {
                    if self.now < until {
                        if let Some(a) = self
                            .items
                            .iter()
                            .find(|a| version_key(a) == key && can_view(a, &self.settings))
                        {
                            let id = identity_key(a);
                            self.dismissed.retain(|k| *k != key);
                            self.choose(id, false);
                        }
                    }
                }
            }
            Choose(id) => self.choose(id, false),
            Cycle(direction) if self.lab.stage == "idle" => self.cycle(direction),
            Satellite if self.satellite() => {
                if let Some(key) = self.secondary() {
                    self.choose(key, false);
                }
            }
            Personal(command) => self.personal(command, FOCUS_MS),
            Hover(inside) => {
                if self.hovered != inside {
                    self.hovered = inside;
                    self.lab.hover(inside, self.now);
                }
            }
            Focus(inside) => self.focus_within = inside,
            Settled => self.readable = true,
            OpenSource => self.open_source(),
            CloseSource => self.close_source(),
            Refresh if self.connection == "online" => self.send(json!({"type":"clinical:refresh"})),
            Follow => {
                if let Some(a) = self.primary() {
                    let id = identity_key(a);
                    toggle(&mut self.unfollowed, id);
                }
            }
            Mute => {
                if let Some(source) = self
                    .primary()
                    .and_then(|a| a["identity"]["source"].as_str())
                {
                    let source = source.to_owned();
                    toggle(&mut self.muted_sources, source);
                }
            }
            Toggle(key) => self.toggle_setting(key),
            Quiet(ms) => {
                self.quiet_until =
                    Some(self.now + if ms == 0 { until_midnight() } else { ms as f64 });
                self.settings["quiet"] = json!(true);
                self.collapse();
            }
            Motion(pref @ ("system" | "full" | "reduced")) => {
                if pref != "reduced" {
                    self.settings["reduced"] = json!(false);
                }
                self.motion_preference = pref;
                self.effects.push(Effect::MotionPreference(pref));
            }
            Load => self.load_lab(),
            Read => self.read_lab(),
            Burn => self.burn(),
            Mask => self.mask(),
            Reveal => self.reveal(),
            Touch => self.lab.touch(self.now),
            _ => {}
        }
        if preview_running && !self.preview_running() {
            self.preview_left = self.preview_left.max(1500.0);
        }
    }

    fn preview_running(&self) -> bool {
        self.view == "expanded"
            && self.reason == "preview"
            && self.lab.stage == "idle"
            && self.readable
            && !self.hovered
            && !self.focus_within
    }

    /// Advance before dispatch. The personal deadline is wall clock based;
    /// preview and reading budgets consume only monotonic time.
    pub fn tick(&mut self, now: f64, wall: f64) {
        let elapsed = (now - self.now).max(0.0);
        self.now = now;
        self.wall = wall;
        if self.preview_running() {
            self.preview_left -= elapsed;
            if self.preview_left <= 0.0 {
                self.compact();
            }
        }
        if self.quiet_until.is_some_and(|t| now >= t) {
            self.quiet_until = None;
            self.settings["quiet"] = json!(false);
        }
        if self.undo.as_ref().is_some_and(|(_, t)| now >= *t) {
            self.undo = None;
        }
        self.advance_reader(elapsed);
        if let Some(deadline) = self.timer.deadline {
            self.timer.remaining = (deadline - wall).max(0.0);
            if !self.timer.announced && wall >= deadline {
                self.timer.announced = true;
                if self.lab.protected() || self.primary().is_some_and(important) {
                    self.pending = self.pending.saturating_add(1);
                } else {
                    self.choose("timer".into(), false);
                }
            }
        }
    }

    /// Relative wake-up, or None while idle. No recurring frame tick.
    pub fn next_ms(&self) -> Option<f64> {
        let mut next = self.reader_wake();
        let mut schedule = |ms: f64| next = Some(next.map_or(ms, |other| other.min(ms)));
        if self.preview_running() {
            schedule(self.preview_left);
        }
        if let Some((_, t)) = &self.undo {
            schedule(*t - self.now);
        }
        if let Some(t) = self.quiet_until {
            schedule(t - self.now);
        }
        if let Some(t) = self.timer.deadline {
            let remaining = t - self.wall;
            if remaining > 0.0 {
                let tick = remaining % 1000.0;
                schedule(if tick == 0.0 { 1000.0 } else { tick });
            }
        }
        // The open source snapshot can outlive a change of island selection.
        for activity in self
            .primary()
            .into_iter()
            .chain(self.source.as_ref())
            .chain(self.source_row())
        {
            if let Some(ms) = self.freshness_wake(activity) {
                schedule(ms);
            }
        }
        next.map(|ms| ms.max(1.0))
    }
}

#[cfg(windows)]
fn until_midnight() -> f64 {
    use windows_sys::Win32::System::SystemInformation::GetLocalTime;
    // SAFETY: GetLocalTime initializes SYSTEMTIME synchronously.
    let t = unsafe {
        let mut t = std::mem::zeroed();
        GetLocalTime(&mut t);
        t
    };
    let seconds = (u32::from(t.wHour) * 60 + u32::from(t.wMinute)) * 60 + u32::from(t.wSecond);
    (86_400_000.0 - f64::from(seconds) * 1000.0 - f64::from(t.wMilliseconds)).max(1000.0)
}
#[cfg(not(windows))]
fn until_midnight() -> f64 {
    use std::time::{SystemTime, UNIX_EPOCH};
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default();
    (86_400_000.0 - (now.as_millis() % 86_400_000) as f64).max(1000.0)
}
