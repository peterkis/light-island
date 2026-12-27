//! Process-owned v2 client for the synthetic workbench. The UI never waits for
//! the socket. A disconnect discards queued private data before waking the HWND.

use futures_util::{SinkExt, StreamExt};
use serde_json::{json, Value};
use std::{
    collections::{HashMap, VecDeque},
    env, io,
    sync::{Arc, Mutex},
    thread,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};
use tokio::{
    net::TcpStream,
    sync::{mpsc, oneshot},
    time::{self, timeout},
};
use tokio_tungstenite::{
    connect_async_with_config,
    tungstenite::{protocol::WebSocketConfig, Message},
    MaybeTlsStream, WebSocketStream,
};

const CAPACITY: usize = 64;
const MAX_COMMAND: usize = 32 * 1024;
const MAX_FRAME: usize = 256 * 1024;
const IO_TIMEOUT: Duration = Duration::from_secs(5);
const REQUEST_TTL: Duration = Duration::from_secs(10);
type Socket = WebSocketStream<MaybeTlsStream<TcpStream>>;

/// Ignore host resolution entirely. A malformed explicit endpoint disables
/// the connection instead of accidentally selecting a different workbench.
pub fn source_port() -> u16 {
    match env::var_os("ISLAND_DEMO_URL") {
        Some(url) => url.to_str().and_then(loopback_port).unwrap_or_default(),
        None => env::var_os("ISLAND_DEMO_PORT").map_or(17322, |value| {
            value
                .to_str()
                .and_then(|p| p.parse().ok())
                .unwrap_or_default()
        }),
    }
}

fn loopback_port(url: &str) -> Option<u16> {
    url.strip_prefix("ws://127.0.0.1:")
        .or_else(|| url.strip_prefix("ws://localhost:"))?
        .strip_suffix("/events")?
        .parse()
        .ok()
}

#[derive(Debug, PartialEq)]
pub enum Event {
    Connection(&'static str),
    Wire(Value),
}

pub struct Network {
    inbox: Arc<Mutex<Inbox>>,
    stop: Option<oneshot::Sender<()>>,
    worker: Option<thread::JoinHandle<()>>,
}

impl Network {
    /// `wake` should post a message, not synchronously dispatch into the UI.
    pub fn start(port: u16, wake: impl Fn() + Send + 'static) -> io::Result<Self> {
        if port == 0 {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "Invalid source port",
            ));
        }
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()?;
        let inbox = Arc::new(Mutex::new(Inbox::default()));
        let shared = inbox.clone();
        let (stop, stopped) = oneshot::channel();
        let worker = thread::Builder::new()
            .name("island-source".into())
            .spawn(move || {
                runtime.block_on(async {
                    tokio::select! {
                        _ = stopped => {},
                        _ = run(port, &shared, wake) => {},
                    }
                });
            })?;
        Ok(Self {
            inbox,
            stop: Some(stop),
            worker: Some(worker),
        })
    }

    pub fn try_recv(&mut self) -> Option<Event> {
        self.inbox.lock().ok()?.pop()
    }

    pub fn send(&self, payload: Value) -> Result<(), &'static str> {
        self.inbox
            .lock()
            .map_err(|_| "Source unavailable")?
            .session
            .as_mut()
            .filter(|s| s.online)
            .ok_or("Source offline")?
            .send(payload)
    }
}

impl Drop for Network {
    fn drop(&mut self) {
        if let Some(stop) = self.stop.take() {
            let _ = stop.send(());
        }
        if let Some(worker) = self.worker.take() {
            let _ = worker.join();
        }
    }
}

#[derive(Default)]
struct Inbox {
    events: VecDeque<Event>,
    session: Option<Session>,
}

impl Inbox {
    fn disconnect(&mut self, status: &'static str) {
        self.session = None;
        self.events.clear();
        self.events.push_back(Event::Connection(status));
    }

    fn connect(&mut self, id: String, writer: mpsc::Sender<String>) {
        self.events.push_back(Event::Wire(
            json!({"type":"transport:session","sourceSessionId":id}),
        ));
        self.events.push_back(Event::Connection("online"));
        self.session = Some(Session {
            id,
            writer,
            online: false,
            reads: HashMap::new(),
            experiments: HashMap::new(),
            completed: VecDeque::new(),
        });
    }

    fn pop(&mut self) -> Option<Event> {
        let event = self.events.pop_front()?;
        // A UI still processing the previous socket cannot use a new writer,
        // even when reconnecting to the same workbench session.
        if event == Event::Connection("online") {
            self.session.as_mut()?.online = true;
        }
        Some(event)
    }

    fn enqueue(&mut self, value: Value, client: &str) -> Result<bool, ()> {
        if !self.session.as_mut().ok_or(())?.accept(&value, client) {
            return Ok(false);
        }
        if self.events.len() >= CAPACITY {
            return Err(());
        }
        self.events.push_back(Event::Wire(value));
        Ok(true)
    }
}

struct Session {
    id: String,
    writer: mpsc::Sender<String>,
    online: bool,
    reads: HashMap<String, (&'static str, Instant)>,
    experiments: HashMap<String, Instant>,
    completed: VecDeque<String>,
}

fn correlation(value: &Value) -> Option<&str> {
    value.as_str().filter(|s| !s.is_empty() && s.len() <= 80)
}

impl Session {
    fn send(&mut self, mut payload: Value) -> Result<(), &'static str> {
        if payload
            .get("sourceSessionId")
            .is_some_and(|id| id != &self.id)
        {
            return Err("Stale source session");
        }
        payload
            .as_object_mut()
            .ok_or("Invalid command")?
            .insert("sourceSessionId".into(), json!(self.id));
        let mut experiment = None;
        let route = match payload["type"].as_str() {
            Some("clinical:sync" | "clinical:refresh") => None,
            Some("clinical:open") => Some(("requestId", "clinical:route")),
            Some("clinical:lab-read") => Some(("requestId", "clinical:lab-report")),
            Some("clinical:source-read") => Some(("ticket", "clinical:source")),
            Some("experiment:result") => {
                let key = correlation(&payload["requestId"]).ok_or("Missing experiment id")?;
                if !matches!(payload["status"].as_str(), Some("applied" | "rejected"))
                    || self
                        .experiments
                        .get(key)
                        .is_none_or(|at| at.elapsed() >= REQUEST_TTL)
                {
                    return Err("Invalid experiment result");
                }
                experiment = Some(key);
                None
            }
            _ => return Err("Island source is read-only"),
        };
        let mut read = None;
        if let Some((field, reply)) = route {
            let key = correlation(&payload[field]).ok_or("Invalid read id")?;
            self.reads.retain(|_, (_, at)| at.elapsed() < REQUEST_TTL);
            if self.reads.len() >= CAPACITY || self.reads.contains_key(key) {
                return Err("Duplicate or over-limit read");
            }
            read = Some((key, reply));
        }
        let text = payload.to_string();
        if text.len() > MAX_COMMAND {
            return Err("Command too large");
        }
        self.writer
            .try_send(text)
            .map_err(|_| "Source busy or disconnected")?;
        if let Some((key, reply)) = read {
            self.reads.insert(key.to_owned(), (reply, Instant::now()));
        }
        if let Some(key) = experiment {
            self.experiments.remove(key);
            if self.completed.len() >= CAPACITY {
                self.completed.pop_front();
            }
            self.completed.push_back(key.to_owned());
        }
        Ok(())
    }

    // This layer checks the envelope and routing. The state owner validates
    // object identity, revision, permissions and the activity/report schemas.
    fn accept(&mut self, value: &Value, client: &str) -> bool {
        if value["sourceSessionId"].as_str() != Some(&self.id) {
            return false;
        }
        match value["type"].as_str() {
            Some("clinical:reset") => {
                self.reads.clear();
                true
            }
            Some(
                "clinical:settings"
                | "clinical:activity"
                | "clinical:snapshot"
                | "clinical:refresh-failed"
                | "clinical:overflow",
            ) => true,
            Some(kind @ ("clinical:route" | "clinical:lab-report" | "clinical:source")) => {
                let field = if kind == "clinical:source" {
                    "ticket"
                } else {
                    "requestId"
                };
                let Some(key) = correlation(&value[field]) else {
                    return false;
                };
                if !self
                    .reads
                    .get(key)
                    .is_some_and(|(expected, at)| *expected == kind && at.elapsed() < REQUEST_TTL)
                {
                    return false;
                }
                self.reads.remove(key);
                true
            }
            Some("experiment:action") if value["targetClientId"].as_str() == Some(client) => {
                let Some(key) = correlation(&value["requestId"]) else {
                    return false;
                };
                self.experiments.retain(|_, at| at.elapsed() < REQUEST_TTL);
                if self.experiments.len() >= CAPACITY
                    || self.experiments.contains_key(key)
                    || self.completed.iter().any(|id| id == key)
                {
                    return false;
                }
                self.experiments.insert(key.to_owned(), Instant::now());
                true
            }
            _ => false,
        }
    }
}

async fn handshake(socket: &mut Socket, client: &str) -> Option<String> {
    let mut session = None;
    loop {
        let raw = match socket.next().await?.ok()? {
            Message::Text(text) => text,
            Message::Ping(_) | Message::Pong(_) => continue,
            _ => return None,
        };
        let value: Value = serde_json::from_str(&raw).ok()?;
        match value["type"].as_str() {
            Some("transport:hello") if session.is_none() && value["protocolVersion"] == 2 => {
                session = Some(correlation(&value["sourceSessionId"])?.to_owned());
                let subscribe = json!({"type":"transport:subscribe","protocolVersion":2,
                    "role":"island","clientId":client});
                socket
                    .send(Message::Text(subscribe.to_string().into()))
                    .await
                    .ok()?;
            }
            // The Node development source also greets historical viewers.
            Some("hello") if session.is_some() => continue,
            Some("transport:ready")
                if session.is_some()
                    && value["sourceSessionId"].as_str() == session.as_deref()
                    && value.get("clientId").is_none_or(|id| id == client)
                    && value.get("role").is_none_or(|role| role == "island")
                    && value.get("protocolVersion").is_none_or(|v| v == 2) =>
            {
                return session
            }
            _ => return None,
        }
    }
}

async fn pump(
    socket: &mut Socket,
    client: &str,
    inbox: &Mutex<Inbox>,
    mut commands: mpsc::Receiver<String>,
    wake: &impl Fn(),
) {
    let mut last_seen = Instant::now();
    let mut heartbeat = time::interval(Duration::from_secs(20));
    heartbeat.tick().await;
    loop {
        let outgoing = tokio::select! {
            frame = socket.next() => {
                let Some(Ok(message)) = frame else { return };
                last_seen = Instant::now();
                match message {
                    Message::Text(raw) => {
                        let Ok(value) = serde_json::from_str(&raw) else { continue };
                        let Ok(accepted) = inbox.lock().map_err(|_| ()).and_then(|mut q| q.enqueue(value, client)) else { return };
                        if accepted { wake(); }
                        continue;
                    }
                    Message::Ping(bytes) => Message::Pong(bytes),
                    Message::Close(_) => return,
                    _ => continue,
                }
            },
            command = commands.recv() => {
                let Some(text) = command else { return };
                Message::Text(text.into())
            },
            _ = heartbeat.tick() => {
                if last_seen.elapsed() > Duration::from_secs(65) { return; }
                Message::Ping(Default::default())
            },
        };
        if !matches!(timeout(IO_TIMEOUT, socket.send(outgoing)).await, Ok(Ok(()))) {
            return;
        }
    }
}

async fn run(port: u16, inbox: &Mutex<Inbox>, wake: impl Fn()) {
    let endpoint = format!("ws://127.0.0.1:{port}/events");
    let now = || {
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
    };
    let client = format!("island-{}-{}", std::process::id(), now().as_nanos());
    let mut delay = 500;
    let config = WebSocketConfig::default()
        .max_message_size(Some(MAX_FRAME))
        .max_frame_size(Some(MAX_FRAME))
        .read_buffer_size(16384)
        .write_buffer_size(16384)
        .max_write_buffer_size(MAX_FRAME * 2);
    loop {
        if let Ok(mut q) = inbox.lock() {
            q.disconnect("connecting");
        }
        wake();
        let mut status = "offline";
        let connecting = connect_async_with_config(&endpoint, Some(config), true);
        if let Ok(Ok((mut socket, _))) = timeout(IO_TIMEOUT, connecting).await {
            if let Ok(Some(id)) = timeout(IO_TIMEOUT, handshake(&mut socket, &client)).await {
                delay = 500;
                let (tx, rx) = mpsc::channel(CAPACITY);
                if let Ok(mut q) = inbox.lock() {
                    q.connect(id, tx);
                }
                wake();
                pump(&mut socket, &client, inbox, rx, &wake).await;
            } else {
                status = "incompatible";
            }
        }
        if let Ok(mut q) = inbox.lock() {
            q.disconnect(status);
        }
        wake();
        time::sleep(Duration::from_millis(
            delay + u64::from(now().subsec_millis() % 251),
        ))
        .await;
        delay = (delay * 2).min(15_000);
    }
}

#[cfg(test)]
mod tests;
