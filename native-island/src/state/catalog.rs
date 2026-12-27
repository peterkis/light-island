//! Projection for the independent search window. Never change the primary
//! island selection, the source reader's ticket, or the personal timer.
use super::*;
use crate::business_wire::{Card, Catalog, Detail, Finding};

#[derive(PartialEq)]
struct Target {
    identity: Value,
    card: Card,
}

#[derive(PartialEq)]
pub(crate) struct ReportScope {
    session: Option<String>,
    blocked: bool,
    targets: Vec<Target>,
}

impl ReportScope {
    pub(crate) fn catalog(&self) -> Catalog {
        if self.blocked {
            Catalog::Blocked
        } else if self.session.is_none() {
            Catalog::Local
        } else {
            Catalog::Online(self.targets.iter().map(|r| r.card.clone()).collect())
        }
    }

    pub(crate) fn revoked_by(&self, new: &Self) -> bool {
        (!self.blocked && new.blocked)
            || (self.session.is_some() && self.session != new.session)
            || self.targets.iter().any(|r| !new.targets.contains(r))
    }

    pub(crate) fn request(&self, index: usize, id: &str) -> Option<Value> {
        let t = self.targets.get(index)?;
        Some(json!({"type":"clinical:lab-read","requestId":id,
            "sourceSessionId":self.session.as_ref()?, "identity":t.identity,
            "version":t.card.version,"reportId":t.card.id}))
    }

    pub(crate) fn decode(&self, index: usize, event: &Value) -> Option<Detail> {
        if event["type"] != "clinical:lab-report"
            || event.get("error").is_some()
            || event["sourceSessionId"].as_str()? != self.session.as_deref()?
        {
            return None;
        }
        let t = self.targets.get(index)?;
        let r = contract::report(
            &event["report"],
            &json!({"identity":t.identity,
            "version":t.card.version,"labRef":{"id":t.card.id}}),
        )?;
        let rows = r["items"]
            .as_array()?
            .iter()
            .map(|entry| {
                let number = |key: &str| {
                    entry[key]
                        .as_number()
                        .map_or_else(|| "—".into(), ToString::to_string)
                };
                Finding {
                    name: entry["name"].as_str().unwrap_or_default().into(),
                    code: entry["abbr"].as_str().unwrap_or_default().into(),
                    value: entry["text"]
                        .as_str()
                        .map_or_else(|| number("value"), str::to_owned),
                    unit: entry["unit"].as_str().unwrap_or_default().into(),
                    reference: if entry["lo"].is_null() && entry["hi"].is_null() {
                        "—".into()
                    } else {
                        format!("{} – {}", number("lo"), number("hi"))
                    },
                    flag: entry["flag"].as_str().unwrap_or("unknown").into(),
                }
            })
            .collect();
        Some(Detail {
            id: t.card.id.clone(),
            version: t.card.version,
            title: r["title"].as_str()?.into(),
            origin: r["source"].as_str()?.into(),
            sample: r["specimen"].as_str()?.into(),
            at: r["reportedAt"].as_str()?.into(),
            rows,
        })
    }
}

impl State {
    pub(crate) fn report_scope(&self, private: bool) -> ReportScope {
        // Standalone sample data is available before the first connection.
        // Losing a connection must never turn a remote list into sample data.
        let blocked = private
            || self.settings["locked"] != false
            || self.settings["fullscreen"] != false
            || self.settings["privacy"] != false
            || self.settings["role"] != "clinician"
            || self.settings["connectivity"] != "fresh"
            || self.connection == "incompatible"
            || (self.session.is_some() && (self.connection != "online" || !self.synchronized));
        let mut scope = ReportScope {
            session: self.session.clone(),
            blocked,
            targets: Vec::new(),
        };
        if blocked || scope.session.is_none() {
            return scope;
        }
        for a in &self.items {
            let Some(id) = a["labRef"]["id"].as_str() else {
                continue;
            };
            if !can_view(a, &self.settings)
                || a["syncedAt"]
                    .as_f64()
                    .is_some_and(|at| at > 0. && self.wall - at > STALE_MS)
            {
                continue;
            }
            scope.targets.push(Target {
                identity: a["identity"].clone(),
                card: Card {
                    id: id.into(),
                    title: a["title"].as_str().unwrap_or_default().into(),
                    site: a["identity"]["campus"].as_str().unwrap_or_default().into(),
                    version: a["version"].as_u64().unwrap_or_default(),
                    flags: a["labRef"]["abnormalCount"].as_u64().unwrap_or_default() as usize,
                },
            });
        }
        scope
    }
    pub(crate) fn report_expiry(&self) -> Option<f64> {
        if !self.synchronized || self.connection != "online" {
            return None;
        }
        self.items
            .iter()
            .filter(|a| a.get("labRef").is_some())
            .filter_map(|a| a["syncedAt"].as_f64())
            .filter(|&at| at > 0. && self.wall <= at + STALE_MS)
            .map(|at| (at + STALE_MS + 1. - self.wall).max(1.))
            .reduce(f64::min)
    }
}
