use super::*;
use tokio::{net::TcpListener, sync::Notify};
use tokio_tungstenite::accept_async;

fn online() -> (Inbox, mpsc::Receiver<String>) {
    let mut inbox = Inbox::default();
    let (tx, rx) = mpsc::channel(CAPACITY);
    inbox.connect("s".into(), tx);
    assert_eq!(
        inbox.pop(),
        Some(Event::Wire(
            json!({"type":"transport:session","sourceSessionId":"s"})
        ))
    );
    assert_eq!(inbox.pop(), Some(Event::Connection("online")));
    (inbox, rx)
}

#[test]
fn launcher_only_selects_a_loopback_events_port() {
    assert_eq!(loopback_port("ws://127.0.0.1:17323/events"), Some(17323));
    assert_eq!(loopback_port("ws://localhost:17322/events"), Some(17322));
    for invalid in [
        "ws://example.org:17322/events",
        "ws://127.0.0.1:123@other:17322/events",
        "ws://127.0.0.1:65536/events",
        "ws://127.0.0.1:17322/config",
    ] {
        assert_eq!(loopback_port(invalid), None);
    }
    assert!(Network::start(0, || {}).is_err());
}

#[test]
fn read_only_commands_are_bounded_and_never_relabel_stale_payloads() {
    let (mut inbox, mut rx) = online();
    let session = inbox.session.as_mut().unwrap();
    for kind in [
        "clinical:reset",
        "clinical:configure",
        "clinical:personal",
        "clinical:scenario",
        "clinical:ack",
        "clinical:complete",
        "experiment:dispatch",
    ] {
        assert!(session.send(json!({"type":kind})).is_err());
    }
    assert!(session
        .send(json!({"type":"clinical:sync","sourceSessionId":"old"}))
        .is_err());
    assert!(session
        .send(json!({"type":"clinical:sync","pad":"x".repeat(MAX_COMMAND)}))
        .is_err());
    assert!(rx.try_recv().is_err());
    session.send(json!({"type":"clinical:sync"})).unwrap();
    assert_eq!(
        serde_json::from_str::<Value>(&rx.try_recv().unwrap()).unwrap(),
        json!({"type":"clinical:sync","sourceSessionId":"s"})
    );
}

#[test]
fn private_correlations_are_single_use_and_reply_specific() {
    let (mut inbox, _rx) = online();
    let session = inbox.session.as_mut().unwrap();
    for (request, field, response) in [
        ("clinical:lab-read", "requestId", "clinical:lab-report"),
        ("clinical:open", "requestId", "clinical:route"),
        ("clinical:source-read", "ticket", "clinical:source"),
    ] {
        let send = json!({"type":request, field:"id"});
        let reply = json!({"type":response,field:"id","sourceSessionId":"s"});
        assert!(!session.accept(&reply, "c"));
        session.send(send.clone()).unwrap();
        assert!(session.send(send).is_err());
        assert!(!session.accept(
            &json!({"type":response,field:"id","sourceSessionId":"other"}),
            "c"
        ));
        let wrong = if response == "clinical:route" {
            "clinical:lab-report"
        } else {
            "clinical:route"
        };
        assert!(!session.accept(
            &json!({"type":wrong,"requestId":"id","sourceSessionId":"s"}),
            "c"
        ));
        assert!(session.accept(&reply, "c"));
        assert!(!session.accept(&reply, "c"));
    }
}

#[test]
fn reset_and_timeout_invalidate_outstanding_reads() {
    let (mut inbox, _rx) = online();
    let session = inbox.session.as_mut().unwrap();
    let reply = json!({"type":"clinical:source","ticket":"id","sourceSessionId":"s"});
    session
        .send(json!({"type":"clinical:source-read","ticket":"id"}))
        .unwrap();
    session.reads.get_mut("id").unwrap().1 -= REQUEST_TTL;
    assert!(!session.accept(&reply, "c"));
    session
        .send(json!({"type":"clinical:source-read","ticket":"id"}))
        .unwrap();
    assert!(session.accept(&json!({"type":"clinical:reset","sourceSessionId":"s"}), "c"));
    assert!(!session.accept(&reply, "c"));
}

#[test]
fn only_targeted_experiments_can_receive_one_result() {
    let (mut inbox, _rx) = online();
    let session = inbox.session.as_mut().unwrap();
    let action = json!({"type":"experiment:action","requestId":"id","targetClientId":"c","sourceSessionId":"s"});
    let answer = json!({"type":"experiment:result","requestId":"id","status":"applied"});
    assert!(!session.accept(&action, "preview"));
    assert!(session.send(answer.clone()).is_err());
    assert!(session.accept(&action, "c"));
    assert!(!session.accept(&action, "c"));
    session.send(answer.clone()).unwrap();
    assert!(session.send(answer).is_err());
    assert!(!session.accept(&action, "c"));
}

#[test]
fn a_slow_consumer_cannot_carry_data_or_correlations_across_reconnects() {
    let (mut inbox, mut rx) = online();
    for id in 0..CAPACITY {
        inbox
            .session
            .as_mut()
            .unwrap()
            .send(json!({"type":"clinical:lab-read","requestId":id.to_string()}))
            .unwrap();
        rx.try_recv().unwrap();
        inbox
            .enqueue(
                json!({"type":"clinical:activity","sourceSessionId":"s"}),
                "c",
            )
            .unwrap();
    }
    assert!(inbox
        .session
        .as_mut()
        .unwrap()
        .send(json!({"type":"clinical:lab-read","requestId":"extra"}))
        .is_err());
    assert!(inbox
        .enqueue(
            json!({"type":"clinical:activity","sourceSessionId":"s"}),
            "c"
        )
        .is_err());
    inbox.disconnect("offline");
    let (new_tx, _new_rx) = mpsc::channel(CAPACITY);
    inbox.connect("s".into(), new_tx);
    assert!(rx.is_closed());
    assert_eq!(inbox.pop(), Some(Event::Connection("offline")));
    assert!(!inbox.session.as_ref().unwrap().online);
    let late = json!({"type":"clinical:lab-report","requestId":"1","sourceSessionId":"s"});
    assert!(!inbox.enqueue(late, "c").unwrap());
}

async fn wait_connection(net: &mut Network, wake: &Notify, expected: &str) {
    loop {
        while let Some(event) = net.try_recv() {
            if matches!(event, Event::Connection(status) if status == expected) {
                return;
            }
        }
        wake.notified().await;
    }
}

#[tokio::test(flavor = "current_thread")]
async fn v2_socket_requires_ready_then_resyncs_after_service_restart() {
    timeout(Duration::from_secs(8), async {
        let listener = TcpListener::bind(("127.0.0.1", 0)).await.unwrap();
        let wake = Arc::new(Notify::new());
        let notify = wake.clone();
        let mut net = Network::start(listener.local_addr().unwrap().port(), move || {
            notify.notify_one()
        })
        .unwrap();
        for session in ["first", "second"] {
            let mut ws = accept_async(listener.accept().await.unwrap().0)
                .await
                .unwrap();
            ws.send(Message::text(
                json!({"type":"transport:hello","protocolVersion":2,"sourceSessionId":session})
                    .to_string(),
            ))
            .await
            .unwrap();
            let subscribe: Value =
                serde_json::from_str(ws.next().await.unwrap().unwrap().to_text().unwrap()).unwrap();
            assert_eq!(subscribe["type"], "transport:subscribe");
            assert_eq!(subscribe["role"], "island");
            assert_eq!(subscribe["protocolVersion"], 2);
            assert!(correlation(&subscribe["clientId"]).is_some());
            assert!(net.send(json!({"type":"clinical:sync"})).is_err());
            ws.send(Message::text(
                json!({"type":"transport:ready","sourceSessionId":session}).to_string(),
            ))
            .await
            .unwrap();
            wait_connection(&mut net, &wake, "online").await;
            net.send(json!({"type":"clinical:sync"})).unwrap();
            let sync: Value =
                serde_json::from_str(ws.next().await.unwrap().unwrap().to_text().unwrap()).unwrap();
            assert_eq!(
                sync,
                json!({"type":"clinical:sync","sourceSessionId":session})
            );
            ws.close(None).await.unwrap();
            wait_connection(&mut net, &wake, "offline").await;
            assert!(net.send(json!({"type":"clinical:refresh"})).is_err());
        }
    })
    .await
    .unwrap();
}

#[tokio::test(flavor = "current_thread")]
async fn incompatible_handshake_never_exposes_a_writer() {
    timeout(Duration::from_secs(5), async {
        let listener = TcpListener::bind(("127.0.0.1", 0)).await.unwrap();
        let wake = Arc::new(Notify::new());
        let notify = wake.clone();
        let mut net = Network::start(listener.local_addr().unwrap().port(), move || {
            notify.notify_one()
        })
        .unwrap();
        let mut ws = accept_async(listener.accept().await.unwrap().0)
            .await
            .unwrap();
        ws.send(Message::text(
            json!({"type":"transport:hello","protocolVersion":1,"sourceSessionId":"old"})
                .to_string(),
        ))
        .await
        .unwrap();
        wait_connection(&mut net, &wake, "incompatible").await;
        assert!(net.send(json!({"type":"clinical:sync"})).is_err());
    })
    .await
    .unwrap();
}
