use super::*;

fn upsert(items: &mut Vec<Value>, activity: Value) -> bool {
    if let Some(previous) = items
        .iter_mut()
        .find(|a| a["identity"] == activity["identity"])
    {
        if previous["version"].as_u64() >= activity["version"].as_u64() {
            return false;
        }
        *previous = activity;
    } else {
        items.insert(0, activity);
    }
    true
}

/// Never retain an entire stale activity for a compact/offline caption.
fn redact(a: &mut Value, offline: bool) {
    a["title"] = a["compact"].clone();
    a["body"] = json!(if offline {
        "来源连接已断开，请重新连接后阅读详情。"
    } else {
        "身份或展示权限不允许查看详情。"
    });
    a["patient"] = json!("详情暂不可用");
    a["sourceState"] = json!(if offline {
        "来源离线"
    } else {
        "详情已保护"
    });
    a["fields"] = json!([]);
    if let Some(obj) = a.as_object_mut() {
        obj.remove("labRef");
    }
    if !offline {
        a["sourceAt"] = Value::Null;
        a["syncedAt"] = Value::Null;
    }
}

impl State {
    /// Losing desktop visibility immediately invalidates both readers. Called
    /// on every hidden frame, without rearming timers or emitting extra effects.
    pub fn platform_private(&mut self) {
        if self.lab.stage != "idle" || self.source.is_some() || self.request.is_some() {
            self.revoke();
        }
    }

    pub(super) fn send(&mut self, payload: Value) {
        self.effects.push(Effect::Send(payload));
    }
    pub fn connection(&mut self, status: &str) {
        let next = match status {
            "online" => "online",
            "connecting" => "connecting",
            "incompatible" => "incompatible",
            _ => "offline",
        };
        if self.connection == next {
            return;
        }
        let was_online = self.connection == "online";
        self.connection = next;
        self.synchronized = false;
        if next == "online" {
            self.send(json!({"type":"clinical:sync"}));
        } else if was_online {
            self.revoke();
            for a in &mut self.items {
                redact(a, true);
            }
        }
    }
    fn revoke(&mut self) {
        self.epoch += 1;
        self.cancel_request();
        self.close_source();
        self.close_lab();
        self.opened.clear();
        self.undo = None;
        if self.panel == "details" || self.panel == "activities" {
            self.panel = "none";
        }
    }
    fn reset_source(&mut self) {
        self.synchronized = false;
        self.revoke();
        self.previews.clear();
        self.items.clear();
        self.overflow = 0;
        self.pending = 0;
        if self.selected.as_deref() != Some("timer") {
            self.select((self.timer.status != "idle").then(|| "timer".into()));
            self.compact();
        }
    }

    // Snapshot validation is transactional. A bad last row must not make the
    // previous records (or current read session) disappear.
    fn apply_snapshot(&mut self, event: &Value, snapshot: bool) -> Option<()> {
        let next = contract::settings(&self.settings, &event["settings"], true)?;
        let mut items = Vec::new();
        if snapshot {
            let raw = event["activities"].as_array()?;
            if raw.len() > LIMIT || event.get("timer").is_some() {
                return None;
            }
            for entry in raw {
                upsert(&mut items, contract::activity(entry)?);
            }
        }
        if ["privacy", "locked", "fullscreen", "role", "connectivity"]
            .into_iter()
            .any(|k| self.settings[k] != next[k])
        {
            self.revoke();
        }
        self.settings = next;
        if snapshot {
            let obsolete = |a: &Value| !items.iter().any(|current| same_revision(current, a));
            if self.items.iter().any(obsolete) {
                self.epoch += 1;
            }
            if self.primary().is_some_and(obsolete) {
                self.panel = "none";
            }
            self.synchronized = true;
            self.items = items;
            self.overflow = 0;
        }
        for a in &mut self.items {
            if !can_view(a, &self.settings) {
                redact(a, false);
            }
        }
        self.reconcile();
        Some(())
    }
    fn reconcile(&mut self) {
        self.refresh_selection();
        self.invalidate_readers();
        if self.selected.as_deref().is_some_and(|k| k != "timer") && self.primary().is_none() {
            self.select(if self.timer.status != "idle" {
                Some("timer".into())
            } else {
                self.items.first().map(identity_key)
            });
            self.compact();
        }
        if self.undo.as_ref().is_some_and(|(key, _)| {
            !self
                .items
                .iter()
                .any(|a| version_key(a) == *key && can_view(a, &self.settings))
        }) {
            self.undo = None;
        }
        self.opened.retain(|key| {
            self.items
                .iter()
                .any(|a| version_key(a) == *key && can_view(a, &self.settings))
        });
    }
    fn activity(&mut self, mut a: Value) {
        let key = identity_key(&a);
        let old = self.items.iter().find(|x| x["identity"] == a["identity"]);
        if let Some(existing) = old {
            if existing["version"].as_u64() >= a["version"].as_u64() {
                return;
            }
            self.epoch += 1;
            if Some(&key) == self.selected.as_ref() {
                self.panel = "none";
            }
        } else if self.items.len() >= LIMIT {
            self.overflow = self.overflow.saturating_add(1);
            return;
        }
        if !can_view(&a, &self.settings) {
            redact(&mut a, false);
        }
        let high = important(&a);
        let source = a["identity"]["source"]
            .as_str()
            .unwrap_or_default()
            .to_owned();
        let lab = a.get("labRef").is_some();
        let was_protected = self.lab.protected();
        upsert(&mut self.items, a);
        self.reconcile();
        if high && !was_protected && !self.primary().is_some_and(important) {
            self.choose(key, false);
        } else if self.view == "expanded" || was_protected {
            if self.selected.as_ref() != Some(&key) {
                self.pending = self.pending.saturating_add(1);
            }
        } else if high
            || (self.settings["quiet"] != true
                && !self.unfollowed.contains(&key)
                && !self.muted_sources.contains(&source))
        {
            self.previews.retain(|_, at| self.now - *at < 10_000.0);
            if self.settings["autoPreview"] == true && !self.previews.contains_key(&source) {
                if self.previews.len() >= LIMIT {
                    if let Some((old, _)) = self.previews.iter().min_by(|a, b| a.1.total_cmp(b.1)) {
                        self.previews.remove(&old.clone());
                    }
                }
                self.previews.insert(source, self.now);
                self.choose(key, true);
                if lab && self.lab.stage == "idle" && self.stale() {
                    self.compact();
                }
            } else {
                self.select(Some(key));
                self.compact();
            }
        } else {
            self.pending = self.pending.saturating_add(1);
        }
    }
    fn experiment(&mut self, action: &Value) -> bool {
        match action["kind"].as_str() {
            Some("view") if !self.lab.protected() => {
                let scenario = &action["scenario"];
                if action.get("scenario").is_some()
                    && scenario != "S01"
                    && contract::route(scenario).is_none()
                {
                    return false;
                }
                match action["mode"].as_str() {
                    Some("compact") => self.collapse(),
                    Some("timer") => self.choose("timer".into(), false),
                    Some("open") => {
                        let key = self
                            .items
                            .iter()
                            .find(|a| a["scenario"] == *scenario)
                            .map(identity_key);
                        self.choose(key.unwrap_or_else(|| "timer".into()), false);
                    }
                    _ => return false,
                }
            }
            Some("personal") => {
                let Some(command @ ("start" | "pause" | "resume" | "end")) =
                    action["command"].as_str()
                else {
                    return false;
                };
                let duration = if let Some(value) = action.get("duration") {
                    let Some(ms) = value
                        .as_f64()
                        .filter(|n| (1000.0..=3_600_000.0).contains(n))
                    else {
                        return false;
                    };
                    ms
                } else {
                    FOCUS_MS
                };
                self.personal(command, duration);
            }
            Some("preferences") => {
                let Some(next) = contract::settings(&self.settings, &action["settings"], false)
                else {
                    return false;
                };
                if action["settings"].get("quiet").is_some() {
                    self.quiet_until = None;
                }
                self.settings = next;
            }
            _ => return false,
        }
        true
    }

    /// Transport verifies protocol, role and connection identity before
    /// delivery. Keep a separate source-session guard for all private replies.
    pub fn receive(&mut self, event: &Value) {
        let Some(kind) = event["type"].as_str() else {
            return;
        };
        if kind == "transport:session" {
            if let Some(id) = event["sourceSessionId"]
                .as_str()
                .filter(|s| !s.is_empty() && s.len() <= 128)
            {
                if self.session.as_deref().is_some_and(|old| old != id) {
                    self.reset_source();
                }
                self.session = Some(id.into());
            }
            return;
        }
        if self.connection != "online"
            || event
                .get("sourceSessionId")
                .is_some_and(|id| id.as_str().is_none() || id.as_str() != self.session.as_deref())
        {
            return;
        }
        match kind {
            "clinical:reset" => self.reset_source(),
            "clinical:settings" | "clinical:snapshot" => {
                self.apply_snapshot(event, kind == "clinical:snapshot");
            }
            "clinical:activity" => {
                if let Some(a) = contract::activity(&event["activity"]) {
                    self.activity(a);
                }
            }
            "clinical:overflow" => {
                if let Some(n) = event["count"]
                    .as_u64()
                    .filter(|n| *n <= 9_007_199_254_740_991)
                {
                    self.overflow = self.overflow.saturating_add(n as usize);
                }
            }
            "experiment:action" if contract::text(&event["requestId"], 80) => {
                let applied = self.experiment(&event["action"]);
                self.send(
                    json!({"type":"experiment:result","requestId":event["requestId"],
                    "status":if applied{"applied"}else{"rejected"}}),
                );
            }
            "clinical:route" => self.receive_route(event),
            "clinical:source" => self.receive_source(event),
            "clinical:lab-report" => self.receive_lab(event),
            "view" if !self.lab.protected() => match event["mode"].as_str() {
                Some("compact") => self.collapse(),
                Some("inbox") => self.expand(),
                _ => {}
            },
            _ => {}
        }
    }
}
