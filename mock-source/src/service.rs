use super::engine::{Engine, Output, SourceCommand};
use axum::{
    extract::{
        ws::{Message, WebSocket, WebSocketUpgrade},
        State,
    },
    http::{HeaderMap, StatusCode},
    response::{IntoResponse, Response},
    routing::get,
    Json, Router,
};
use serde_json::{json, Value};
use std::{
    collections::HashMap,
    sync::{Arc, Mutex},
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};
use tokio::{
    sync::{mpsc, watch},
    time::timeout,
};
use uuid::Uuid;

const MAX_COMMAND: usize = 32768;
const TIMEOUT: Duration = Duration::from_secs(5);

fn now() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as i64
}

struct Viewer {
    out: mpsc::Sender<Message>,
    cancel: watch::Sender<bool>,
    experiments: HashMap<String, Instant>,
}
struct StateData {
    engine: Engine,
    viewers: HashMap<String, Viewer>,
}
pub struct Source {
    id: String,
    data: Mutex<StateData>,
}

impl Source {
    pub fn new() -> Result<Arc<Self>, String> {
        Ok(Arc::new(Self {
            id: Uuid::new_v4().to_string(),
            data: Mutex::new(StateData {
                engine: Engine::new()?,
                viewers: HashMap::new(),
            }),
        }))
    }

    fn message(&self, mut body: Value) -> Message {
        body["sourceSessionId"] = json!(self.id);
        Message::Text(body.to_string().into())
    }

    fn send(&self, peer: &Viewer, value: Value) {
        let msg = self.message(value);
        if matches!(&msg,Message::Text(text) if text.len()>262144)
            || peer.out.try_send(msg).is_err()
        {
            peer.cancel.send_replace(true);
        }
    }

    // Commit the state change and enqueue its events in the same order.
    // Slow readers are disconnected instead of dropping invalidations.
    fn deliver(&self, data: &StateData, out: Output, to: Option<&str>) {
        for event in out.events {
            for p in data.viewers.values() {
                self.send(p, event.clone());
            }
        }
        if let (Some(reply), Some(p)) = (out.reply, to.and_then(|id| data.viewers.get(id))) {
            self.send(p, reply);
        }
    }

    pub fn control(&self, value: Value) -> Result<(), String> {
        let mut data = self.data.lock().map_err(|_| "source unavailable")?;
        if value["type"] == "experiment:dispatch" {
            let action = &value["action"];
            validate_action(action)?;
            let id = match value.get("targetClientId") {
                Some(v) => v.as_str().ok_or("invalid client")?.to_owned(),
                None if data.viewers.len() == 1 => data.viewers.keys().next().unwrap().clone(),
                _ => return Err("select one connected viewer".into()),
            };
            let peer = data.viewers.get_mut(&id).ok_or("no viewer")?;
            peer.experiments
                .retain(|_, when| when.elapsed() < Duration::from_secs(10));
            if peer.experiments.len() >= 64 {
                return Err("too many pending actions".into());
            }
            let request = Uuid::new_v4().to_string();
            peer.experiments.insert(request.clone(), Instant::now());
            self.send(peer,json!({"type":"experiment:action","requestId":request,"targetClientId":id,"action":action}));
            return Ok(());
        }
        let cmd: SourceCommand = serde_json::from_value(value).map_err(|_| "invalid command")?;
        if cmd.is_read() && !matches!(cmd, SourceCommand::Refresh) {
            return Err("expected simulation".into());
        }
        let out = data.engine.handle(cmd, now(), "")?;
        self.deliver(&data, out, None);
        Ok(())
    }

    fn receive(&self, id: &str, value: Value) -> Result<(), String> {
        if value["sourceSessionId"] != self.id {
            return Err("wrong session".into());
        }
        let mut data = self.data.lock().map_err(|_| "source unavailable")?;
        let peer = data.viewers.get_mut(id).ok_or("disconnected")?;
        if value["type"] == "experiment:result" {
            let key = value["requestId"].as_str().ok_or("missing request")?;
            if !matches!(value["status"].as_str(), Some("applied" | "rejected"))
                || !peer
                    .experiments
                    .remove(key)
                    .is_some_and(|t| t.elapsed() < Duration::from_secs(10))
            {
                return Err("invalid receipt".into());
            }
            return Ok(());
        }
        let command: SourceCommand =
            serde_json::from_value(value).map_err(|_| "invalid request")?;
        if !command.is_read() {
            return Err("read-only viewer".into());
        }
        let out = data.engine.handle(command, now(), id)?;
        self.deliver(&data, out, Some(id));
        Ok(())
    }
}

pub fn router(source: Arc<Source>) -> Router {
    Router::new()
        .route("/events", get(upgrade))
        .route("/api/health", get(health))
        .route("/api/clinical-state", get(snapshot))
        .with_state(source)
}
async fn health(State(state): State<Arc<Source>>) -> Result<Json<Value>, StatusCode> {
    let data = state
        .data
        .lock()
        .map_err(|_| StatusCode::SERVICE_UNAVAILABLE)?;
    let clients = data
        .viewers
        .keys()
        .map(|id| json!({"clientId":id,"role":"island"}))
        .collect::<Vec<_>>();
    Ok(Json(
        json!({"name":"samewave-mock","sourceSessionId":state.id,"protocolVersion":2,"clients":clients}),
    ))
}
async fn snapshot(State(state): State<Arc<Source>>) -> Result<Json<Value>, StatusCode> {
    let data = state
        .data
        .lock()
        .map_err(|_| StatusCode::SERVICE_UNAVAILABLE)?;
    Ok(Json(data.engine.snapshot()))
}
async fn upgrade(
    State(source): State<Arc<Source>>,
    headers: HeaderMap,
    ws: WebSocketUpgrade,
) -> Response {
    if headers.contains_key("origin") {
        return StatusCode::FORBIDDEN.into_response();
    }
    ws.max_frame_size(MAX_COMMAND)
        .max_message_size(MAX_COMMAND)
        .write_buffer_size(16384)
        .max_write_buffer_size(524288)
        .on_upgrade(move |socket| session(source, socket))
}

async fn session(source: Arc<Source>, mut socket: WebSocket) {
    let hello = source.message(json!({"type":"transport:hello","protocolVersion":2}));
    if !matches!(timeout(TIMEOUT, socket.send(hello)).await, Ok(Ok(()))) {
        return;
    }
    let Ok(Some(Ok(Message::Text(raw)))) = timeout(TIMEOUT, socket.recv()).await else {
        return;
    };
    let Ok(sub) = serde_json::from_str::<Value>(&raw) else {
        return;
    };
    let Some(id) = sub["clientId"]
        .as_str()
        .filter(|s| !s.is_empty() && s.len() <= 80)
    else {
        return;
    };
    if sub["type"] != "transport:subscribe"
        || sub["protocolVersion"] != 2
        || sub["role"] != "island"
    {
        return;
    }
    let (out, mut rx) = mpsc::channel(64);
    let (cancel, mut stop) = watch::channel(false);
    {
        let Ok(mut data) = source.data.lock() else {
            return;
        };
        if data.viewers.len() >= 8 || data.viewers.contains_key(id) {
            return;
        }
        let viewer = Viewer {
            out,
            cancel,
            experiments: HashMap::new(),
        };
        source.send(
            &viewer,
            json!({"type":"transport:ready","protocolVersion":2,"role":"island","clientId":id}),
        );
        data.viewers.insert(id.into(), viewer);
    }
    loop {
        let next = tokio::select! {
            biased;
            _=stop.changed()=>break,
            msg=rx.recv()=>msg,
            frame=socket.recv()=>match frame{
                Some(Ok(Message::Text(text)))=>{
                    if !serde_json::from_str(&text).ok().is_some_and(|v|source.receive(id,v).is_ok()){
                        break
                    }
                    continue
                },
                Some(Ok(Message::Ping(data)))=>Some(Message::Pong(data)),
                Some(Ok(Message::Pong(_)))=>continue,
                _=>break,
            }
        };
        let Some(msg) = next else { break };
        if !matches!(timeout(TIMEOUT, socket.send(msg)).await, Ok(Ok(()))) {
            break;
        }
    }
    if let Ok(mut data) = source.data.lock() {
        data.viewers.remove(id);
        data.engine.disconnect(id);
    }
}
fn validate_action(action: &Value) -> Result<(), String> {
    let kind = action["kind"].as_str().ok_or("Missing experiment kind")?;
    match kind {
        "view" => {
            if !action["mode"]
                .as_str()
                .is_some_and(|s| ["open", "compact", "timer"].contains(&s))
            {
                return Err("Invalid view experiment".into());
            }
            if let Some(id) = action.get("scenario") {
                if !id
                    .as_str()
                    .is_some_and(|s| s == "S01" || (2..=15).any(|i| s == format!("S{i:02}")))
                {
                    return Err("Invalid scenario".into());
                }
            }
        }
        "personal" => {
            if !action["command"]
                .as_str()
                .is_some_and(|s| ["start", "pause", "resume", "end"].contains(&s))
            {
                return Err("Invalid personal experiment".into());
            }
            if let Some(duration) = action.get("duration") {
                if !duration
                    .as_u64()
                    .is_some_and(|d| (1000..=3600000).contains(&d))
                {
                    return Err("Invalid timer duration".into());
                }
            }
        }
        "preferences" => {
            let settings = action["settings"]
                .as_object()
                .ok_or("Invalid presentation settings")?;
            for (key, value) in settings {
                match key.as_str() {
                    "reduced" | "quiet" | "compactText" | "backgroundDark" | "hideIdle"
                    | "autoPreview"
                        if value.is_boolean() => {}
                    "dock"
                        if value
                            .as_str()
                            .is_some_and(|s| ["notch", "floating"].contains(&s)) => {}
                    "textScale" if value.as_f64().is_some_and(|v| (1.0..=2.25).contains(&v)) => {}
                    _ => {
                        return Err("Presentation settings cannot grant source authorization".into())
                    }
                }
            }
        }
        _ => return Err("Unsupported experiment action".into()),
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use futures_util::{SinkExt, StreamExt};
    use tokio::net::{TcpListener, TcpStream};
    use tokio_tungstenite::{
        connect_async, tungstenite::Message as Frame, MaybeTlsStream, WebSocketStream,
    };
    type Client = WebSocketStream<MaybeTlsStream<TcpStream>>;

    async fn recv(socket: &mut Client) -> Value {
        let frame = timeout(TIMEOUT, socket.next())
            .await
            .unwrap()
            .unwrap()
            .unwrap();
        serde_json::from_str(frame.to_text().unwrap()).unwrap()
    }
    async fn send(socket: &mut Client, mut body: Value, id: &str) {
        body["sourceSessionId"] = json!(id);
        socket
            .send(Frame::Text(body.to_string().into()))
            .await
            .unwrap();
    }
    async fn start() -> (Arc<Source>, String) {
        let listener = TcpListener::bind(("127.0.0.1", 0)).await.unwrap();
        let addr = format!("ws://{}/events", listener.local_addr().unwrap());
        let state = Source::new().unwrap();
        let api = router(state.clone());
        tokio::spawn(async move { axum::serve(listener, api).await.unwrap() });
        (state, addr)
    }
    async fn viewer(endpoint: &str, name: &str, id: &str) -> Client {
        let (mut c, _) = connect_async(endpoint).await.unwrap();
        let hello = recv(&mut c).await;
        assert_eq!(hello["sourceSessionId"], id);
        assert_eq!(hello["protocolVersion"], 2);
        send(&mut c,json!({"type":"transport:subscribe","clientId":name,"role":"island","protocolVersion":2}),id).await;
        let ready = recv(&mut c).await;
        assert_eq!(ready["type"], "transport:ready");
        assert_eq!(ready["clientId"], name);
        c
    }
    #[tokio::test]
    async fn read_only_session_empty_revision_and_revocation() {
        let (src, url) = start().await;
        let mut a = viewer(&url, "A", &src.id).await;
        let mut b = viewer(&url, "B", &src.id).await;
        send(&mut a, json!({"type":"clinical:sync"}), &src.id).await;
        assert_eq!(recv(&mut a).await["activities"], json!([]));
        let publish = json!({"type":"clinical:scenario","scenario":"S04","labVariant":"baseline"});
        src.control(publish.clone()).unwrap();
        for c in [&mut a, &mut b] {
            assert_eq!(recv(c).await["type"], "clinical:settings");
            assert_eq!(recv(c).await["type"], "clinical:activity");
        }
        let item = src.data.lock().unwrap().engine.snapshot()["activities"][0].clone();
        let identity = &item["identity"];
        let read = json!({"type":"clinical:lab-read","requestId":"one","identity":identity,
            "version":1,"reportId":item["labRef"]["id"]});
        send(&mut a, read.clone(), &src.id).await;
        assert_eq!(recv(&mut a).await["report"]["version"], 1);
        send(&mut a,json!({"type":"clinical:open","identity":identity,"routeKind":"reports","version":1,"requestId":"route"}),&src.id).await;
        let ticket = recv(&mut a).await["ticket"].clone();
        assert!(ticket.is_string());
        let detail = json!({"type":"clinical:source-read","ticket":ticket});
        send(&mut b, detail.clone(), &src.id).await;
        assert!(recv(&mut b).await["error"].is_string());
        send(&mut a, detail.clone(), &src.id).await;
        assert_eq!(recv(&mut a).await["labReport"]["version"], 1);
        src.control(publish).unwrap();
        assert_eq!(recv(&mut a).await["type"], "clinical:settings");
        assert_eq!(recv(&mut a).await["activity"]["version"], 2);
        for msg in [read.clone(), detail] {
            send(&mut a, msg, &src.id).await;
            assert!(recv(&mut a).await["error"].is_string());
        }
        src.control(json!({"type":"clinical:withdraw","identity":identity}))
            .unwrap();
        assert_eq!(recv(&mut a).await["activities"][0]["withdrawn"], true);
        src.control(json!({"type":"clinical:delete","identity":identity}))
            .unwrap();
        assert_eq!(recv(&mut a).await["activities"], json!([]));
        send(
            &mut a,
            json!({"type":"clinical:scenario","scenario":"S01"}),
            &src.id,
        )
        .await;
        assert!(matches!(
            timeout(TIMEOUT, a.next()).await.unwrap(),
            None | Some(Err(_)) | Some(Ok(Frame::Close(_)))
        ));
        assert_eq!(
            src.data.lock().unwrap().engine.snapshot()["activities"],
            json!([])
        );
    }
    #[tokio::test]
    async fn rejects_foreign_session_and_browser_and_ambiguous_control() {
        use tokio_tungstenite::tungstenite::client::IntoClientRequest;
        let (src, url) = start().await;
        let mut browser = url.as_str().into_client_request().unwrap();
        browser
            .headers_mut()
            .insert("origin", "http://localhost".parse().unwrap());
        assert!(connect_async(browser).await.is_err());
        let mut a = viewer(&url, "A", &src.id).await;
        let mut b = viewer(&url, "B", &src.id).await;
        let mut cmd = json!({"type":"experiment:dispatch","action":{"kind":"personal","command":"start","duration":7500}});
        assert!(src.control(cmd.clone()).is_err());
        cmd["targetClientId"] = json!("A");
        src.control(cmd).unwrap();
        assert_eq!(recv(&mut a).await["targetClientId"], "A");
        assert!(src.control(json!({"type":"experiment:dispatch","targetClientId":"A","action":{"kind":"preferences","settings":{"role":"clinician"}}})).is_err());
        send(&mut b, json!({"type":"clinical:sync"}), "stale").await;
        assert!(matches!(
            timeout(TIMEOUT, b.next()).await.unwrap(),
            None | Some(Err(_)) | Some(Ok(Frame::Close(_)))
        ));
    }
}
