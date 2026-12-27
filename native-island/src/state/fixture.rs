//! Deterministic synthetic controller snapshots for the offline parity runner.
//! These are never consumed by a live connection or written to preferences.
use super::*;

fn choice(value: &Value, choices: &[&'static str]) -> &'static str {
    choices
        .iter()
        .copied()
        .find(|s| value == *s)
        .unwrap_or(choices[0])
}
fn strings(value: &Value) -> Vec<String> {
    value
        .as_array()
        .into_iter()
        .flatten()
        .take(LIMIT)
        .filter_map(|s| s.as_str().map(String::from))
        .collect()
}
impl State {
    pub fn fixture(frame: &Value) -> Self {
        let c = &frame["state"];
        let mut state = Self::default();
        if let Some(settings) = contract::fixture_settings(&state.settings, &c["settings"]) {
            state.settings = settings;
        }
        state.connection = choice(
            &c["connection"],
            &["online", "connecting", "offline", "incompatible"],
        );
        state.now = frame["now"].as_f64().unwrap_or_default();
        state.wall = c["wall"].as_f64().unwrap_or_default();
        state.view = choice(&c["view"], &["idle", "compact", "expanded"]);
        state.panel = choice(&c["panel"], &["none", "details", "settings", "activities"]);
        state.reason = choice(&c["reason"], &["explicit", "preview"]);
        state.route = choice(
            &c["route"],
            &[
                "idle",
                "requesting",
                "opened",
                "requested",
                "unauthorized",
                "mismatch",
                "failed",
            ],
        );
        state.motion_preference = choice(&c["motionPreference"], &["system", "full", "reduced"]);
        state.reduced = c["reduced"] == true
            || state.settings["reduced"] == true
            || state.motion_preference == "reduced";
        state.hovered = c["hovered"] == true;
        state.focus_within = c["focusWithin"] == true;
        state.muted_sources = strings(&c["mutedSources"]);
        state.overflow = c["queue"]["overflow"].as_u64().unwrap_or_default() as usize;
        state.items = c["queue"]["items"]
            .as_array()
            .into_iter()
            .flatten()
            .take(LIMIT)
            .filter_map(contract::activity)
            .collect();
        state.selected = c["selected"].as_str().map(String::from);
        if let Some(a) = contract::activity(&c["selectedActivity"]) {
            if !state
                .items
                .iter()
                .any(|item| item["identity"] == a["identity"])
            {
                state.items.insert(0, a.clone());
            }
            if state.selected.as_deref() != Some("timer") {
                state.selected = Some(identity_key(&a));
            }
        }
        state.refresh_selection();
        if c["undo"].is_object() {
            state.undo = Some(("fixture".into(), state.now + 4000.0));
        }
        if c["stale"] == true {
            state.settings["connectivity"] = json!("stale");
        }
        let t = &c["timer"];
        state.timer.status = choice(&t["status"], &["idle", "running", "paused"]);
        state.timer.duration = t["duration"].as_f64().unwrap_or(FOCUS_MS);
        state.timer.remaining = c["remaining"]
            .as_f64()
            .or_else(|| t["remaining"].as_f64())
            .unwrap_or(state.timer.duration);
        state.timer.deadline = t["deadline"].as_f64();
        let lab = &c["lab"];
        state.lab.stage = choice(
            &lab["stage"],
            &["idle", "alert", "sum", "read", "burn", "done"],
        );
        state.lab.stage_at = lab["stageAt"].as_f64().unwrap_or_default();
        state.lab.privacy = lab["privacy"] == true;
        state.lab.loading = lab["loading"] == true;
        state.lab.remaining = lab["remaining"].as_f64().unwrap_or(60_000.0);
        state.lab.session = lab["session"].as_u64().unwrap_or_default();
        // Reference frames cannot rehydrate a cleared report.
        if matches!(state.lab.stage, "sum" | "read") {
            state.lab.report = state
                .primary()
                .and_then(|a| contract::report(&lab["report"], a));
        }
        state
    }
}
