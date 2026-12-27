use super::*;
use serde_json::json;

#[test]
fn an_in_flight_show_cannot_turn_a_dismissed_reader_back_into_a_live_reader() {
    let mut r = Route {
        live: None,
        pending: Some(1),
        sent: true,
    };
    assert!(r.opened(1, 1, 42));
    r.pending = Some(2);
    r.sent = true;
    r.live.as_mut().unwrap().closing = Some(75);
    assert!(!r.opened(9, 1, 42));
    assert_eq!(r.pending, Some(2));
    assert!(!r.opened(2, 1, 42));
    assert!(!r.sent && r.pending.is_none());
    assert_eq!(r.live.unwrap().closing, Some(75));
    r.live = None;
    r.pending = Some(3);
    r.sent = true;
    assert!(r.opened(3, 3, 55));
    assert_eq!(r.live.unwrap().id, 3);
}

#[test]
fn validated_launch_policy_and_fault_switches() {
    let parse = |args: &[&str]| Config::parse(args.iter().map(|v| v.to_string()));
    let config = parse(&[]).unwrap();
    assert_eq!(config.idle_ms, 30_000);
    assert_eq!(config.preferred, Backend::Gpu);
    let override_config = parse(&[
        "--business-renderer=cpu",
        "--business-idle-ms=0",
        "--qa-business-no-device",
    ])
    .unwrap();
    assert_eq!(override_config.idle_ms, 0);
    assert_eq!(override_config.preferred, Backend::Software);
    assert!(override_config.fault.is_none());
    assert!(parse(&["--business-idle-ms=300001"]).is_err());
    assert!(parse(&["--business-idle-ms=-1"]).is_err());
    assert!(parse(&["--business-idle-ms=1", "--business-idle-ms=1"]).is_err());
    assert!(parse(&["--business-renderer=web"]).is_err());
    assert!(parse(&["--business-renderer=cpu", "--business-renderer=auto"]).is_err());
    assert_eq!(
        parse(&["--qa-native", "--qa-business-loss"]).unwrap().fault,
        Some("--qa-device-loss")
    );
}

#[test]
fn only_a_single_matching_request_can_finish_before_its_deadline() {
    let pending = || PendingRead {
        window: 7,
        generation: 3,
        ticket: 11,
        slot: 0,
        request_id: "B".into(),
        due: 5010,
    };
    let mut owner = Reader {
        generation: 3,
        pending: Some(pending()),
        ..Default::default()
    };
    let event = |id| json!({"type":"clinical:lab-report","requestId":id});
    assert!(owner.finish(Some(&event("A")), 15).is_none());
    assert!(owner.pending.is_some());
    assert!(matches!(
        owner.finish(Some(&event("B")), 5010),
        Some(Command::Result {
            window: 7,
            generation: 3,
            ticket: 11,
            report: None,
            ..
        })
    ));
    assert!(owner.finish(Some(&event("B")), 10000).is_none());
    owner.pending = Some(pending());
    owner.invalidate();
    assert!(owner.pending.is_none());
    assert!(owner.finish(Some(&event("B")), 100).is_none());
    owner.pending = Some(pending());
    assert!(owner.finish(None, 100).is_none());
}
