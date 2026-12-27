use super::*;

const WALL: f64 = 1_800_000_000_000.0;
const CONTRACT: &str = include_str!("../../../shared/source-contract.json");
const REPORTS: &str = include_str!("../../../shared/lab-fixtures.json");

#[test]
fn business_catalog_is_independent_of_the_active_island_and_timer() {
    use crate::business_wire::Catalog;
    let local = State::default();
    assert!(matches!(
        local.report_scope(false).catalog(),
        Catalog::Local
    ));
    assert!(matches!(
        local.report_scope(true).catalog(),
        Catalog::Blocked
    ));

    let mut s = online();
    assert!(matches!(s.report_scope(false).catalog(), Catalog::Blocked));
    s.action(Action::Personal("start"));
    let deadline = s.timer.deadline;
    assert!(deadline.is_some());
    let a = item("report-baseline");
    s.receive(&snapshot(&[item("S02-0"), a.clone()]));
    let previous = (s.selected.clone(), s.epoch, s.lab.stage);
    let scope = s.report_scope(false);
    let Catalog::Online(cards) = scope.catalog() else {
        panic!()
    };
    assert_eq!(cards.len(), 1);
    assert_eq!(cards[0].id, a["labRef"]["id"]);
    assert!(scope.request(1, "req").is_none());
    let request = scope.request(0, "req").unwrap();
    assert_eq!(request["type"], "clinical:lab-read");
    assert_eq!(request["sourceSessionId"], "A");
    assert_eq!(request["identity"], a["identity"]);
    let e = json!({"type":"clinical:lab-report","requestId":"req","sourceSessionId":"A","report":report(&a)});
    let detail = scope.decode(0, &e).unwrap();
    assert_eq!(detail.id, cards[0].id);
    assert_eq!(detail.rows.len(), 8);
    assert!(scope.decode(1, &e).is_none());
    for field in ["id", "version", "identity", "items"] {
        let mut bad = e.clone();
        bad["report"][field] = Value::Null;
        assert!(scope.decode(0, &bad).is_none());
    }
    let mut old = e.clone();
    old["sourceSessionId"] = json!("B");
    assert!(scope.decode(0, &old).is_none());
    s.receive(&e);
    assert_eq!((s.selected.clone(), s.epoch, s.lab.stage), previous);
    assert!(s.lab.report.is_none());
    assert_eq!(s.timer.deadline, deadline);
}

#[test]
fn business_catalog_rejects_old_authority_even_outside_the_primary_card() {
    use crate::business_wire::Catalog;
    let mut s = online();
    let a = item("report-baseline");
    let mut next = a.clone();
    next["version"] = json!(2);
    let mut withdrawn = a.clone();
    withdrawn["withdrawn"] = json!(true);
    s.receive(&snapshot(&[item("S02-0"), a.clone()]));
    let original = s.report_scope(false);
    assert!(original.request(0, "r").is_some());
    assert!(original.revoked_by(&s.report_scope(true)));
    let mut malformed = s.clone();
    malformed.receive(&snapshot(&[json!({"bad":"input"})]));
    assert!(!original.revoked_by(&malformed.report_scope(false)));
    for event in [
        snapshot(&[item("S02-0")]),
        snapshot(&[withdrawn]),
        snapshot(&[next.clone()]),
        json!({"type":"clinical:activity","activity":next}),
        json!({"type":"clinical:settings","settings":{"role":"none"}}),
        json!({"type":"clinical:settings","settings":{"privacy":true}}),
        json!({"type":"clinical:settings","settings":{"connectivity":"stale"}}),
        json!({"type":"clinical:settings","settings":{"locked":true}}),
        json!({"type":"clinical:settings","settings":{"fullscreen":true}}),
        json!({"type":"clinical:reset"}),
        json!({"type":"transport:session","sourceSessionId":"B"}),
        Value::Null,
    ] {
        let mut changed = s.clone();
        if event.is_null() {
            changed.connection("offline");
        } else {
            changed.receive(&event);
        }
        let scope = changed.report_scope(false);
        assert!(original.revoked_by(&scope), "{event}");
        assert!(!matches!(scope.catalog(), Catalog::Local));
        if let Some(req) = scope.request(0, "request") {
            assert_ne!(req["version"], a["version"]);
        }
    }
    assert_eq!(s.report_expiry(), Some(STALE_MS + 1.));
    s.tick(100., WALL + STALE_MS + 1.);
    assert!(original.revoked_by(&s.report_scope(false)));
    assert!(s.report_scope(false).request(0, "req").is_none());
    assert_eq!(s.report_expiry(), None);
}

fn item(name: &str) -> Value {
    let fixtures: Vec<Value> = serde_json::from_str(CONTRACT).unwrap();
    fixtures.iter().find(|f| f["name"] == name).unwrap()["snapshot"]["activities"][0].clone()
}
fn report(a: &Value) -> Value {
    let mut r = serde_json::from_str::<Value>(REPORTS).unwrap()["baseline"].clone();
    r["identity"] = a["identity"].clone();
    r["version"] = a["version"].clone();
    r["id"] = a["labRef"]["id"].clone();
    r
}
fn online() -> State {
    let mut s = State::default();
    s.tick(0.0, WALL);
    s.receive(&json!({"type":"transport:session","sourceSessionId":"A"}));
    s.connection("online");
    s.effects.clear();
    s
}
fn push(s: &mut State, a: &Value) {
    s.receive(&json!({"type":"clinical:activity","activity":a}));
}
fn snapshot(a: &[Value]) -> Value {
    json!({"type":"clinical:snapshot","settings":{},"activities":a})
}
fn last_send(s: &State) -> &Value {
    let Effect::Send(v) = s.effects.last().unwrap() else {
        panic!("missing read request");
    };
    v
}
fn with_lab(stage: &str) -> (State, Value) {
    let mut s = online();
    s.reduced = false;
    let a = item("report-baseline");
    push(&mut s, &a);
    assert_eq!(s.lab.stage, "alert");
    if stage == "alert" {
        return (s, Value::Null);
    }
    s.action(Action::Load);
    assert_eq!(s.effects.first(), Some(&Effect::Capture(true)));
    assert_eq!(last_send(&s)["type"], "clinical:lab-read");
    let response = json!({"type":"clinical:lab-report","requestId":last_send(&s)["requestId"],"report":report(&a)});
    if stage == "loading" {
        return (s, response);
    }
    s.receive(&response);
    assert!(s.lab.report.is_some());
    if stage != "sum" {
        s.action(Action::Read);
    }
    if stage == "burn" {
        s.action(Action::Burn);
    }
    assert_eq!(s.lab.stage, stage);
    (s, response)
}

#[test]
fn all_golden_snapshots_validate_before_becoming_authoritative() {
    let fixtures: Vec<Value> = serde_json::from_str(CONTRACT).unwrap();
    assert_eq!(fixtures.len(), 95);
    for fixture in fixtures {
        let mut s = online();
        s.receive(&fixture["snapshot"]);
        let expected = fixture["snapshot"]["activities"].as_array().unwrap();
        assert_eq!(s.items.len(), expected.len(), "{}", fixture["name"]);
        for a in expected {
            assert_eq!(
                Some(a),
                contract::activity(a).as_ref(),
                "{}",
                fixture["name"]
            );
        }
    }
}

#[test]
fn rejected_snapshot_cannot_revoke_or_grant_access() {
    let (mut s, _) = with_lab("read");
    let mut malformed = snapshot(&[item("S02-0"), json!({"scenario":"S04"})]);
    malformed["settings"] = json!({"privacy":true});
    s.receive(&malformed);
    s.receive(&json!({"type":"clinical:snapshot","settings":{},"activities":[],"timer":{}}));
    s.receive(&json!({"type":"clinical:settings","settings":{"role":"finance","reduced":true}}));
    assert!(s.lab.report.is_some());
    assert_eq!(s.settings["privacy"], false);
    assert_eq!(s.settings["role"], "clinician");
    assert_eq!(s.items.len(), 1);
}

#[test]
fn loss_of_authority_drops_every_reader_phase_and_late_replies() {
    for stage in ["alert", "loading", "sum", "read", "burn"] {
        let (base, response) = with_lab(stage);
        let mut revision = base.items[0].clone();
        revision["version"] = json!(2);
        let mut withdrawn = base.items[0].clone();
        withdrawn["withdrawn"] = json!(true);
        for change in [
            snapshot(&[]),
            snapshot(&[withdrawn]),
            snapshot(std::slice::from_ref(&revision)),
            json!({"type":"clinical:activity","activity":revision}),
            json!({"type":"clinical:settings","settings":{"privacy":true}}),
            json!({"type":"clinical:settings","settings":{"role":"none"}}),
            json!({"type":"clinical:settings","settings":{"connectivity":"stale"}}),
            json!({"type":"clinical:settings","settings":{"fullscreen":true}}),
            json!({"type":"clinical:settings","settings":{"locked":true}}),
            json!({"type":"clinical:reset"}),
            json!({"type":"transport:session","sourceSessionId":"B"}),
            Value::Null,
        ] {
            let mut s = base.clone();
            s.effects.clear();
            if change.is_null() {
                s.connection("offline");
            } else {
                s.receive(&change);
            }
            s.receive(&response);
            assert_eq!(s.lab.stage, "idle", "{stage} {change}");
            assert!(s.lab.report.is_none());
            assert!(s.epoch > base.epoch);
            if stage != "alert" {
                assert!(s.effects.contains(&Effect::Capture(false)));
            }
        }
    }
}

#[test]
fn mask_resumes_monotonic_budget_and_burn_is_finite() {
    let (mut s, _) = with_lab("read");
    s.tick(3000.0, WALL + 500.0);
    s.action(Action::Hover(true));
    assert_eq!(s.next_ms(), Some(5000.0));
    s.tick(7000.0, WALL - 500.0);
    assert_eq!(s.lab.remaining, 57_000.0);
    s.tick(9000.0, WALL);
    assert!(s.lab.privacy);
    assert_eq!(s.lab.remaining, 56_000.0);
    s.action(Action::Reveal);
    s.action(Action::Hover(false));
    s.tick(65_000.0, WALL);
    assert_eq!(s.lab.stage, "burn");
    assert!(s.lab.report.is_none());
    assert_eq!(s.next_ms(), Some(50.0));
    s.tick(65_050.0, WALL);
    assert_eq!(s.lab.stage, "done");
    assert!(s.lab.report.is_none());
    s.tick(66_750.0, WALL);
    assert_eq!(s.surface(), "compact");
}
#[test]
fn capture_failure_timeout_and_invalid_reports_do_not_start_a_read() {
    let (base, response) = with_lab("loading");
    let mut s = base.clone();
    s.capture_failed();
    s.receive(&response);
    assert!(s.lab.report.is_none());
    let mut s = base.clone();
    s.tick(5000.0, WALL + 5000.0);
    s.receive(&response);
    assert!(!s.lab.loading && s.lab.report.is_none());
    let mut bad = response.clone();
    bad["report"]["items"][1]["id"] = bad["report"]["items"][0]["id"].clone();
    let mut s = base;
    s.receive(&bad);
    s.action(Action::Read);
    assert_eq!(s.lab.stage, "sum");
    assert!(!s.lab.error.is_empty());
}

fn source_reply(s: &mut State, activity: &Value) -> (Value, Value) {
    s.action(Action::OpenSource);
    let route = json!({"type":"clinical:route","requestId":last_send(s)["requestId"],
        "identity":activity["identity"],"version":activity["version"],
        "ticket":"12345678-abcd-1234-bcde-000000000000"});
    s.receive(&route);
    assert_eq!(last_send(s)["type"], "clinical:source-read");
    let source = json!({"type":"clinical:source","ticket":route["ticket"],"activity":activity,"labReport":report(activity)});
    (route, source)
}

#[test]
fn source_expiry_wakes_without_a_selected_activity_and_preserves_timer() {
    let mut s = online();
    let mut a = item("report-baseline");
    a["syncedAt"] = json!(WALL - STALE_MS + 300.0);
    s.receive(&snapshot(std::slice::from_ref(&a)));
    s.select(Some(identity_key(&a)));
    let (_, reply) = source_reply(&mut s, &a);
    s.receive(&reply);
    assert!(s.source_report.is_some());
    s.choose("timer".into(), false);
    assert!(s.primary().is_none());
    assert_eq!(s.next_ms(), Some(301.0));
    s.action(Action::Personal("start"));
    let before = s.timer.deadline.unwrap();
    s.effects.clear();
    s.tick(300.0, WALL + 300.0);
    assert!(s.source_report.is_some());
    assert_eq!(s.next_ms(), Some(1.0));
    s.tick(301.0, WALL + 301.0);
    assert!(s.source.is_none() && s.source_report.is_none());
    assert_eq!(s.effects, vec![Effect::CloseSource]);
    assert_eq!(s.timer.deadline, Some(before));
    s.receive(&reply);
    assert!(s.source_report.is_none());
}

#[test]
fn source_expiry_checks_both_the_reply_and_the_authoritative_activity() {
    let mut s = online();
    let mut a = item("report-baseline");
    a["syncedAt"] = json!(WALL);
    s.receive(&snapshot(std::slice::from_ref(&a)));
    s.select(Some(identity_key(&a)));
    let (_, reply) = source_reply(&mut s, &a);
    let mut old = reply.clone();
    old["activity"]["syncedAt"] = json!(WALL - STALE_MS - 1.0);
    let mut rejected = s.clone();
    rejected.receive(&old);
    assert!(rejected.source.is_none() && rejected.source_report.is_none());
    let mut sooner = reply.clone();
    sooner["activity"]["syncedAt"] = json!(WALL - STALE_MS + 500.0);
    s.receive(&sooner);
    assert!(s.source_report.is_some());
    assert_eq!(s.next_ms(), Some(501.0));
    a["syncedAt"] = json!(WALL - STALE_MS + 50.0);
    s.receive(&snapshot(std::slice::from_ref(&a)));
    s.choose("timer".into(), false);
    assert_eq!(s.next_ms(), Some(51.0));
    s.tick(51.0, WALL + 51.0);
    assert!(s.source_report.is_none() && s.source.is_none());
    assert_eq!(s.next_ms(), None);
}

#[test]
fn source_window_and_delayed_ticket_must_match_live_revision() {
    let (mut s, _) = with_lab("read");
    let a = s.items[0].clone();
    let (route, source) = source_reply(&mut s, &a);
    let mut deleted = s.clone();
    deleted.receive(&snapshot(&[]));
    deleted.receive(&source);
    assert!(deleted.source.is_none());
    s.receive(&source);
    assert!(s.source_report.is_some());
    assert_eq!(s.effects.last(), Some(&Effect::OpenSource));
    s.receive(&snapshot(&[]));
    assert!(s.effects.contains(&Effect::CloseSource));
    assert!(s.source_report.is_none() && s.source.is_none());
    s.receive(&route);
    s.receive(&source);
    assert!(s.source_report.is_none() && s.source.is_none());
}

#[test]
fn desktop_experiments_and_disconnect_never_rebase_the_personal_deadline() {
    let mut s = online();
    assert_eq!(s.next_ms(), None);
    s.receive(&json!({"type":"experiment:action","requestId":"A","action":{"kind":"personal","command":"start","duration":12_000}}));
    assert_eq!(last_send(&s)["status"], "applied");
    let deadline = s.timer.deadline;
    s.receive(&json!({"type":"experiment:action","requestId":"B","action":{"kind":"preferences","settings":{"role":"finance"}}}));
    assert_eq!(last_send(&s)["status"], "rejected");
    s.tick(5000.0, WALL + 5000.0);
    push(&mut s, &item("S03-0"));
    s.receive(&json!({"type":"clinical:reset"}));
    s.connection("offline");
    assert_eq!(s.timer.deadline, deadline);
    s.action(Action::Personal("pause"));
    s.tick(8000.0, WALL + 8000.0);
    assert_eq!(s.timer.remaining, 7000.0);
    s.action(Action::Personal("resume"));
    s.tick(15000.0, WALL + 15000.0);
    assert_eq!(s.surface(), "rich");
    assert_eq!(s.timer.remaining, 0.0);
    assert_eq!(s.next_ms(), None);
}
#[test]
fn preview_pauses_and_dismissal_is_local_and_undoable() {
    let mut s = online();
    push(&mut s, &item("S02-0"));
    assert_eq!(s.surface(), "alert");
    s.action(Action::Settled);
    s.tick(2000.0, WALL + 2000.0);
    s.action(Action::Hover(true));
    s.tick(10_000.0, WALL + 10_000.0);
    s.action(Action::Hover(false));
    assert_eq!(s.next_ms(), Some(2000.0));
    s.action(Action::Dismiss);
    assert_eq!(s.surface(), "idle");
    assert!(s.undo());
    s.action(Action::Undo);
    assert_eq!(s.surface(), "rich");
    assert_eq!(s.items.len(), 1);
    assert!(s.effects.is_empty());
}

#[test]
fn source_reader_and_private_correlations_never_leak_into_outgoing_layers() {
    let (mut s, _) = with_lab("read");
    s.action(Action::OpenSource);
    assert!(s.request.is_some());
    let transition = s.presentation();
    assert!(transition.request.is_none());
    assert!(transition.session.is_none());
    assert!(transition.effects.is_empty());
    assert_eq!(transition.primary(), s.primary());
    assert_eq!(transition.lab.report, s.lab.report);

    s.action(Action::Mask);
    assert!(s.lab.report.is_some());
    assert!(s.presentation().lab.report.is_none());
    s.platform_private();
    let epoch = s.epoch;
    assert!(s.lab.report.is_none());
    assert!(s.request.is_none());
    assert_eq!(s.effects.last(), Some(&Effect::Capture(false)));
    s.platform_private();
    assert_eq!(s.epoch, epoch);
}

#[test]
fn selection_tracks_identity_when_the_queue_reorders_and_replaces_records() {
    let mut s = online();
    let a = item("S02-0");
    let b = item("S04-0");
    push(&mut s, &a);
    push(&mut s, &b);
    assert_eq!(s.primary(), Some(&a));
    s.receive(&snapshot(&[b.clone(), a.clone()]));
    assert_eq!(s.primary(), Some(&a));
    s.receive(&snapshot(std::slice::from_ref(&b)));
    assert_eq!(s.primary(), Some(&b));
    assert_eq!(s.surface(), "compact");
    s.receive(&snapshot(&[]));
    assert!(s.primary().is_none());
    assert_eq!(s.surface(), "idle");
}

#[test]
fn clearing_immediately_invalidates_the_report_in_both_motion_modes() {
    for reduced in [false, true] {
        for action in [Action::Burn, Action::Escape] {
            let (mut s, late) = with_lab("read");
            let before = s.epoch;
            s.reduced = reduced;
            s.action(action);
            assert_eq!(s.lab.stage, "burn");
            assert!(s.epoch > before && s.lab.report.is_none());
            assert_eq!(s.next_ms(), Some(50.0));
            s.tick(49.99, WALL - 1000.);
            s.receive(&late);
            assert_eq!(s.lab.stage, "burn");
            assert!(s.presentation().lab.report.is_none());
            assert!(!s.effects.contains(&Effect::Capture(false)));
            s.tick(50., WALL + 50.);
            assert_eq!(s.lab.stage, "done");
            assert!(s.effects.contains(&Effect::Capture(false)));
            assert_eq!(s.next_ms(), Some(1700.));
        }
    }
}

#[test]
fn untrusted_nested_fields_and_invalid_correlations_stay_out_of_requests() {
    let mut s = online();
    let mut a = item("S02-0");
    a["scenario"] = json!("S+2");
    push(&mut s, &a);
    assert!(s.items.is_empty());
    a["scenario"] = json!("S02");
    a["identity"]["extra"] = json!("never echo");
    a["fields"][0]["extra"] = json!("do not render");
    push(&mut s, &a);
    assert!(s.items[0]["fields"][0].get("extra").is_none());
    s.action(Action::OpenSource);
    let request = last_send(&s).clone();
    assert!(request["identity"].get("extra").is_none());
    let mut route = json!({"type":"clinical:route","requestId":request["requestId"],
        "identity":request["identity"],"version":request["version"],
        "ticket":"------------------------------------","sourceSessionId":"B"});
    s.receive(&route);
    assert_eq!(s.route, "requesting");
    route["sourceSessionId"] = json!("A");
    s.receive(&route);
    assert_eq!(s.route, "failed");
    assert_eq!(last_send(&s), &request);
}

#[test]
fn changing_motion_after_disposal_preserves_the_deadline_and_cannot_reveal_the_report() {
    for (at, deadline) in [(0., 50.), (49., 50.)] {
        let (mut s, late) = with_lab("burn");
        let before = s.epoch;
        s.reduced = true;
        s.tick(at, WALL + at);
        assert_eq!(before, s.epoch);
        assert!(s.lab.report.is_none());
        assert_eq!(s.next_ms(), Some(deadline - at));
        s.reduced = false;
        s.receive(&late);
        assert!(s.presentation().lab.report.is_none());
        s.tick(deadline, WALL + deadline);
        assert_eq!(s.lab.stage, "done");
        assert!(s.effects.contains(&Effect::Capture(false)));
    }
}
