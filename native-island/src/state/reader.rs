//! Request correlation and the monotonic lifetime of the transient lab view.
//! No report is kept in the mirror. The standalone source viewer has its own
//! snapshot; both readers are invalidated against the same authoritative list.
use super::*;
use uuid::Uuid;

const REQUEST_MS: f64 = 5000.0;
const READ_MS: f64 = 60_000.0;
const PRIVACY_MS: f64 = 8000.0;

#[derive(Clone)]
pub struct Lab {
    pub stage: &'static str,
    pub stage_at: f64,
    pub session: u64,
    pub report: Option<Value>,
    pub remaining: f64,
    pub loading: bool,
    pub error: &'static str,
    pub privacy: bool,
    target: Option<Value>,
    request: Option<String>,
    timeout: Option<f64>,
    privacy_at: Option<f64>,
    paused: bool,
    capture: bool,
}
impl Default for Lab {
    fn default() -> Self {
        Self {
            stage: "idle",
            stage_at: 0.0,
            session: 0,
            report: None,
            remaining: READ_MS,
            loading: false,
            error: "",
            privacy: false,
            target: None,
            request: None,
            timeout: None,
            privacy_at: None,
            paused: false,
            capture: false,
        }
    }
}
impl Lab {
    fn presentation(&self) -> Self {
        Self {
            stage: self.stage,
            stage_at: self.stage_at,
            session: self.session,
            report: if self.privacy {
                None
            } else {
                self.report.clone()
            },
            remaining: self.remaining,
            loading: self.loading,
            error: self.error,
            privacy: self.privacy,
            ..Self::default()
        }
    }
    fn stage(&mut self, stage: &'static str, at: f64, deadline: Option<f64>) {
        self.stage = stage;
        self.stage_at = at;
        self.timeout = deadline;
    }
    pub(super) fn protected(&self) -> bool {
        matches!(self.stage, "read" | "burn" | "done")
    }
    pub(super) fn hover(&mut self, inside: bool, now: f64) {
        match self.stage {
            "read" if !self.privacy => self.paused = inside,
            "alert" => self.timeout = (!inside).then_some(now + 2500.0),
            _ => {}
        }
    }
    pub(super) fn touch(&mut self, now: f64) {
        if self.stage == "read" && !self.privacy {
            self.privacy_at = Some(now + PRIVACY_MS);
        }
    }
}

#[derive(Clone)]
pub(super) struct Pending {
    target: Value,
    request_id: String,
    ticket: Option<String>,
    timeout: f64,
}

impl State {
    /// Snapshot only what the outgoing island layer can draw. A standalone
    /// source, a transport session, capture state and pending tickets must
    /// never gain another owner just because the shell is still in motion.
    pub fn presentation(&self) -> Self {
        let primary = self.primary();
        let items = self
            .items
            .iter()
            .map(|a| {
                if primary.is_some_and(|p| std::ptr::eq(p, a)) && self.panel != "activities" {
                    a.clone()
                } else {
                    contract::copy(
                        a,
                        &[
                            "identity",
                            "version",
                            "priority",
                            "scenario",
                            "scope",
                            "withdrawn",
                            "sourceAt",
                            "compact",
                        ],
                    )
                }
            })
            .collect();
        Self {
            settings: self.settings.clone(),
            connection: self.connection,
            view: self.view,
            reason: self.reason,
            panel: self.panel,
            route: self.route,
            motion_preference: self.motion_preference,
            reduced: self.reduced,
            hovered: self.hovered,
            focus_within: self.focus_within,
            items,
            overflow: self.overflow,
            selected: self.selected.clone(),
            selected_row: self.selected_row,
            timer: self.timer.clone(),
            lab: self.lab.presentation(),
            epoch: self.epoch,
            wall: self.wall,
            undo: self.undo.clone(),
            opened: self.opened.clone(),
            muted_sources: self.muted_sources.clone(),
            unfollowed: self.unfollowed.clone(),
            ..Self::default()
        }
    }

    pub(super) fn cancel_request(&mut self) {
        self.request = None;
        self.route = "idle";
    }
    pub(super) fn close_source(&mut self) {
        self.cancel_request();
        self.source_error = "";
        self.source_report = None;
        if self.source.take().is_some() {
            self.epoch += 1;
            self.effects.push(Effect::CloseSource);
        }
    }
    fn route_error(&mut self, error: &'static str) {
        self.request = None;
        self.route = error;
        self.source_error = match error {
            "mismatch" => "对象或版本不匹配，已阻止打开",
            "unauthorized" => "授权已变化，请重新登录",
            _ => "未能打开来源，请重试",
        };
        if self.lab.stage == "idle" {
            self.reason = "explicit";
            self.view = "expanded";
            self.panel = "details";
        }
    }
    pub(super) fn open_source(&mut self) {
        if self.lab.stage == "burn" || self.lab.stage == "done" {
            return;
        }
        if self.stale() {
            self.route_error("failed");
            return;
        }
        let Some(a) = self.primary().filter(|a| can_view(a, &self.settings)) else {
            self.route_error("unauthorized");
            return;
        };
        let id = Uuid::new_v4().to_string();
        let message = json!({"type":"clinical:open","requestId":id,
            "identity":a["identity"],"version":a["version"],"routeKind":a["routeKind"]});
        let pending = Pending {
            target: a.clone(),
            request_id: id,
            ticket: None,
            timeout: self.now + REQUEST_MS,
        };
        self.close_source();
        self.route = "requesting";
        self.request = Some(pending);
        self.send(message);
    }
    pub(super) fn receive_route(&mut self, event: &Value) {
        let Some(p) = &self.request else {
            return;
        };
        if event["requestId"] != p.request_id || p.ticket.is_some() {
            return;
        }
        if let Some(error) = event.get("error") {
            self.route_error(match error.as_str() {
                Some("mismatch") => "mismatch",
                Some("unauthorized") => "unauthorized",
                _ => "failed",
            });
            return;
        }
        if self.unavailable()
            || self.stale()
            || !self.primary().is_some_and(|a| same_revision(&p.target, a))
            || contract::identity(&event["identity"]).as_ref() != Some(&p.target["identity"])
            || event["version"] != p.target["version"]
        {
            self.route_error("mismatch");
            return;
        }
        let Some(ticket) = event["ticket"].as_str().filter(|s| {
            s.len() == 36
                && !s.bytes().any(|b| b.is_ascii_uppercase())
                && Uuid::try_parse(s).is_ok()
        }) else {
            self.route_error("failed");
            return;
        };
        if let Some(p) = &mut self.request {
            p.ticket = Some(ticket.to_owned());
            p.timeout = self.now + REQUEST_MS;
        }
        self.route = "requested";
        self.send(json!({"type":"clinical:source-read","ticket":ticket}));
        if self.surface() == "alert" && self.lab.stage == "idle" {
            self.compact();
        }
    }
    pub(super) fn receive_source(&mut self, event: &Value) {
        let Some(p) = &self.request else {
            return;
        };
        if p.ticket.is_none() || event["ticket"].as_str() != p.ticket.as_deref() {
            return;
        }
        if event.get("error").is_some() {
            self.route_error("failed");
            return;
        }
        let Some(a) = contract::activity(&event["activity"]).filter(|a| {
            same_revision(&p.target, a)
                && can_view(a, &self.settings)
                && !self.stale_activity(a)
                && !self.stale()
                && self
                    .primary()
                    .is_some_and(|current| same_revision(a, current))
        }) else {
            self.route_error("mismatch");
            return;
        };
        if a.get("labRef").is_some() {
            let Some(report) = contract::report(&event["labReport"], &a) else {
                self.route_error("mismatch");
                return;
            };
            self.source_report = Some(report);
        }
        remember(&mut self.opened, version_key(&a));
        self.source = Some(a);
        self.request = None;
        self.route = "opened";
        self.effects.push(Effect::OpenSource);
    }
    pub(super) fn source_row(&self) -> Option<&Value> {
        let source = self.source.as_ref()?;
        self.items.iter().find(|a| same_revision(source, a))
    }
    // A same-revision sync may carry a different timestamp. Both the retained
    // snapshot and its current authorization must still be fresh.
    pub(crate) fn source_authorized(&self) -> bool {
        self.source
            .as_ref()
            .is_some_and(|a| can_view(a, &self.settings) && !self.stale_activity(a))
            && self
                .source_row()
                .is_some_and(|a| !self.stale_activity(a) && can_view(a, &self.settings))
    }
    fn invalidate_source(&mut self) {
        if self.source.is_some() && !self.source_authorized() {
            self.close_source();
        }
    }
    pub(super) fn invalidate_readers(&mut self) {
        self.invalidate_source();
        let valid = |a: &Value| {
            !self.unavailable()
                && !self.stale()
                && self.primary().is_some_and(|b| same_revision(a, b))
        };
        let drop_pending = self.request.as_ref().is_some_and(|p| !valid(&p.target));
        let drop_lab = self.lab.target.as_ref().is_some_and(|a| !valid(a));
        if drop_pending {
            self.cancel_request();
        }
        if drop_lab {
            self.close_lab();
        }
    }

    pub(super) fn start_lab(&mut self, preview: bool) {
        self.lab = Lab {
            session: self.lab.session + 1,
            target: self.primary().cloned(),
            ..Lab::default()
        };
        self.lab.stage(
            "alert",
            self.now,
            (!self.hovered).then_some(self.now + 7000.0),
        );
        if !preview {
            self.load_lab();
        }
    }
    fn release_capture(&mut self) {
        if self.lab.capture {
            self.lab.capture = false;
            self.effects.push(Effect::Capture(false));
        }
    }
    pub(super) fn close_lab(&mut self) {
        if self.lab.stage == "idle" {
            return;
        }
        self.epoch += 1;
        self.release_capture();
        self.lab = Lab {
            session: self.lab.session,
            ..Lab::default()
        };
        self.compact();
    }
    pub(super) fn load_lab(&mut self) {
        if !matches!(self.lab.stage, "sum" | "alert")
            || self.lab.loading
            || self.lab.report.is_some()
        {
            return;
        }
        self.invalidate_readers();
        let Some(a) = &self.lab.target else {
            return;
        };
        let id = Uuid::new_v4().to_string();
        let message = json!({"type":"clinical:lab-read","requestId":id,"identity":a["identity"],
            "version":a["version"],"reportId":a["labRef"]["id"]});
        self.lab.request = Some(id);
        self.lab.loading = true;
        self.lab.error = "";
        self.lab.stage("sum", self.now, Some(self.now + REQUEST_MS));
        self.lab.capture = true;
        self.effects.push(Effect::Capture(true));
        self.send(message);
    }
    fn load_error(&mut self, msg: &'static str) {
        self.lab.loading = false;
        self.lab.request = None;
        self.lab.timeout = None;
        self.lab.error = msg;
        self.release_capture();
    }
    pub fn capture_failed(&mut self) {
        if self.lab.stage == "sum" && self.lab.loading {
            self.lab.capture = false;
            self.load_error("无法启用窗口捕获保护，请重试或打开来源");
        } else {
            self.close_lab();
        }
    }
    pub fn send_failed(&mut self, message: &Value) {
        match message["type"].as_str() {
            Some("clinical:lab-read")
                if self.lab.request.is_some()
                    && self.lab.request.as_deref() == message["requestId"].as_str() =>
            {
                self.load_error("模拟来源未连接，请重试")
            }
            Some("clinical:open")
                if self
                    .request
                    .as_ref()
                    .is_some_and(|p| message["requestId"] == p.request_id) =>
            {
                self.route_error("failed")
            }
            Some("clinical:source-read")
                if self.request.as_ref().is_some_and(|p| {
                    p.ticket.is_some() && message["ticket"].as_str() == p.ticket.as_deref()
                }) =>
            {
                self.route_error("failed")
            }
            _ => {}
        }
    }
    pub(super) fn receive_lab(&mut self, event: &Value) {
        if self.lab.stage != "sum"
            || !self.lab.capture
            || self.lab.request.is_none()
            || event["requestId"].as_str() != self.lab.request.as_deref()
        {
            return;
        }
        self.invalidate_readers();
        let Some(a) = &self.lab.target else {
            return;
        };
        if let Some(report) =
            contract::report(&event["report"], a).filter(|_| event.get("error").is_none())
        {
            self.lab.loading = false;
            self.lab.request = None;
            self.lab.timeout = None;
            self.lab.report = Some(report);
        } else {
            self.load_error("对象、版本、权限或报告格式已变化，请重试");
        }
    }
    pub(super) fn read_lab(&mut self) {
        if self.lab.stage != "sum" || self.lab.report.is_none() || !self.lab.capture {
            return;
        }
        self.lab.stage("read", self.now, None);
        self.lab.remaining = READ_MS;
        self.lab.paused = self.hovered;
        self.lab.touch(self.now);
    }
    pub(super) fn mask(&mut self) {
        if self.lab.stage == "read" && !self.lab.privacy {
            self.epoch += 1;
            self.lab.privacy = true;
            self.lab.privacy_at = None;
            self.lab.paused = false;
        }
    }
    pub(super) fn reveal(&mut self) {
        if self.lab.stage == "read" && self.lab.privacy {
            self.lab.privacy = false;
            self.lab.paused = self.hovered;
            self.lab.touch(self.now);
        }
    }
    pub(super) fn burn(&mut self) {
        if self.lab.stage != "read" {
            return;
        }
        // Keep the reader geometry briefly while handing off to the check mark.
        // Invalidate any outgoing snapshot before the next paint in both modes.
        self.lab.stage("burn", self.now, Some(self.now + 50.0));
        self.lab.privacy_at = None;
        self.lab.privacy = false;
        self.lab.remaining = 0.0;
        self.lab.report = None;
        self.epoch += 1;
    }
    fn finish_read(&mut self) {
        self.close_lab();
        if self.pending == 0 {
            return;
        }
        self.pending = 0;
        let next = self
            .ordered()
            .into_iter()
            .find(|a| Some(identity_key(a)) != self.selected && can_view(a, &self.settings))
            .map(identity_key);
        if let Some(id) = next {
            self.choose(id, true);
        }
    }
    pub(super) fn advance_reader(&mut self, elapsed: f64) {
        self.invalidate_source();
        if self.lab.stage != "idle" && self.stale() {
            self.close_lab();
        }
        if self.request.as_ref().is_some_and(|p| self.now >= p.timeout) {
            self.route_error("failed");
        }
        if self.lab.stage == "read" {
            let mut consume = if self.lab.paused { 0.0 } else { elapsed };
            if let Some(at) = self.lab.privacy_at.filter(|t| self.now >= *t) {
                // A delayed UI wake must not extend the budget past the
                // automatic privacy mask, which also resumes the clock.
                if self.lab.paused {
                    consume = self.now - at;
                }
                self.mask();
            }
            self.lab.remaining = (self.lab.remaining - consume).max(0.0);
            if self.lab.remaining == 0.0 {
                self.burn();
            }
        }
        if self.lab.timeout.is_some_and(|t| self.now >= t) {
            match self.lab.stage {
                "alert" => self.close_lab(),
                "sum" => self.load_error("报告读取超时，请重试"),
                "burn" => {
                    self.epoch += 1;
                    self.lab.stage("done", self.now, Some(self.now + 1700.0));
                    self.release_capture();
                }
                "done" => self.finish_read(),
                _ => {}
            }
        }
    }
    pub(super) fn reader_wake(&self) -> Option<f64> {
        let deadlines = [
            self.request.as_ref().map(|p| p.timeout),
            self.lab.timeout,
            self.lab.privacy_at,
            (self.lab.stage == "read" && !self.lab.paused)
                .then(|| self.now + self.lab.remaining.min(100.0)),
        ];
        deadlines
            .into_iter()
            .flatten()
            .map(|t| t - self.now)
            .reduce(f64::min)
    }
}
