//! The island owns activation and authorization. All expensive child I/O is
//! behind the bounded link. Only an explicit entry can foreground a window.
mod process;
use self::process::{Event, Link};
use crate::{
    business_wire::{self as wire, Backend, Command, Signal, Tool},
    network::Network,
    state::{ReportScope, State},
    window::{Env, Wake},
};
use serde_json::Value;
use uuid::Uuid;
use windows_sys::Win32::{
    System::SystemInformation::GetTickCount64,
    UI::WindowsAndMessaging::{
        AllowSetForegroundWindow, GetWindowThreadProcessId, ShowWindowAsync, SW_HIDE,
    },
};

const OPEN_MS: u64 = 15_000;
const DISMISS_MS: u64 = 1_000;

#[cfg(test)]
mod tests;

#[derive(Clone, Copy)]
pub(crate) struct Config {
    idle_ms: u64,
    preferred: Backend,
    qa: bool,
    fault: Option<&'static str>,
}
impl Config {
    pub fn parse(args: impl IntoIterator<Item = String>) -> Result<Self, &'static str> {
        let mut idle = None;
        let mut backend = None;
        let mut qa = false;
        let mut fault = None;
        for arg in args {
            if let Some(v) = arg.strip_prefix("--business-idle-ms=") {
                let delay = v
                    .parse::<u64>()
                    .ok()
                    .filter(|&n| n <= 300_000)
                    .ok_or("Expected --business-idle-ms=0..300000")?;
                if idle.replace(delay).is_some() {
                    return Err("Duplicate business idle interval");
                }
            } else if let Some(v) = arg.strip_prefix("--business-renderer=") {
                let value = match v {
                    "auto" => Backend::Gpu,
                    "cpu" => Backend::Software,
                    _ => return Err("Expected --business-renderer=auto|cpu"),
                };
                if backend.replace(value).is_some() {
                    return Err("Duplicate business renderer");
                }
            } else if arg == "--qa-native" {
                qa = true;
            } else if arg == "--qa-business-no-device" {
                fault = Some("--qa-no-device");
            } else if arg == "--qa-business-loss" {
                fault = Some("--qa-device-loss");
            }
        }
        Ok(Self {
            idle_ms: idle.unwrap_or(30_000),
            preferred: backend.unwrap_or(Backend::Gpu),
            qa,
            fault: if qa { fault } else { None },
        })
    }
}

#[derive(Default, Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Status {
    #[default]
    Idle,
    Starting,
    Hardware,
    Software,
    Warm,
    Closing,
    Missing,
    Exited,
    Blocked,
}
impl Status {
    pub fn label(self) -> &'static str {
        match self {
            Self::Idle => "工具 · 按需启动",
            Self::Starting => "工具 · 启动中",
            Self::Hardware => "工具 · GPUI 硬件加速",
            Self::Software => "工具 · CPU 兼容模式",
            Self::Warm => "工具 · 窗口已关，等待回收",
            Self::Closing => "工具 · 正在退出",
            Self::Missing => "工具启动失败 · 请检查同目录的 samewave-business.exe",
            Self::Exited => "工具已中断 · 可重新打开",
            Self::Blocked => "已锁定 · 暂停业务窗口",
        }
    }
}

fn now() -> u64 {
    // SAFETY: process-independent monotonic uptime, no external pointer.
    unsafe { GetTickCount64() }
}

#[derive(Clone, Copy)]
struct Live {
    id: u64,
    handle: usize,
    closing: Option<u64>,
}
fn owned(handle: usize, child: u32) -> bool {
    let mut pid = 0;
    // SAFETY: read the owner first. Never act on recycled handles.
    handle != 0
        && child != 0
        && unsafe { GetWindowThreadProcessId(handle as _, &mut pid) } != 0
        && pid == child
}

#[derive(Default)]
struct Route {
    live: Option<Live>,
    pending: Option<u64>,
    sent: bool,
}
impl Route {
    // A duplicate Show can already be in the pipe when the island
    // revokes this reader. Its acknowledgement cannot cancel Dismiss.
    fn opened(&mut self, request: u64, window: u64, handle: usize) -> bool {
        if self.pending != Some(request) || !self.sent || window == 0 {
            return false;
        }
        self.pending = None;
        self.sent = false;
        if self
            .live
            .is_some_and(|v| v.id == window && v.closing.is_some())
        {
            return false;
        }
        // An extremely fast close may have destroyed the HWND before
        // delivery. Record the id so its ordered Closed can retire it.
        self.live = Some(Live {
            id: window,
            handle,
            closing: None,
        });
        true
    }
}

struct PendingRead {
    window: u64,
    generation: u64,
    ticket: u64,
    slot: usize,
    request_id: String,
    due: u64,
}
#[derive(Default)]
struct Reader {
    scope: Option<ReportScope>,
    generation: u64,
    pending: Option<PendingRead>,
}
impl Reader {
    fn invalidate(&mut self) {
        self.scope = None;
        self.pending = None;
        self.generation += 1;
    }
    fn finish(&mut self, event: Option<&Value>, at: u64) -> Option<Command> {
        let pending = self.pending.as_ref()?;
        if let Some(reply) = event {
            if reply["type"] != "clinical:lab-report" || reply["requestId"] != pending.request_id {
                return None;
            }
        }
        let read = self.pending.take()?;
        if read.generation != self.generation {
            return None;
        }
        let report = event
            .filter(|_| at < read.due)
            .and_then(|r| self.scope.as_ref()?.decode(read.slot, r));
        Some(Command::Result {
            window: read.window,
            generation: read.generation,
            ticket: read.ticket,
            report,
            expires: at + wire::READ_MS,
        })
    }
}
pub(crate) struct Business {
    config: Config,
    wake: Wake,
    link: Option<Link>,
    ready: bool,
    pid: u32,
    mode: Backend,
    sequence: u64,
    starts: usize,
    routes: [Route; 2],
    reader: Reader,
    pub status: Status,
    idle_at: Option<u64>,
    open_due: Option<u64>,
    quit_due: Option<u64>,
    reduced: bool,
}
impl Business {
    pub fn new(config: Config, wake: Wake) -> Self {
        Self {
            config,
            wake,
            link: None,
            ready: false,
            pid: 0,
            mode: config.preferred,
            sequence: 0,
            starts: 0,
            routes: Default::default(),
            reader: Default::default(),
            status: Status::Idle,
            idle_at: None,
            open_due: None,
            quit_due: None,
            reduced: true,
        }
    }
    pub fn open(&mut self, tool: Tool, state: &State, env: &Env) {
        if Self::locked(state, env) {
            self.status = Status::Blocked;
            return;
        }
        self.reduced = state.reduced;
        self.idle_at = None;
        let index = tool.index();
        if self.routes[index].pending.is_some() {
            return;
        }
        self.sequence += 1;
        self.routes[index].pending = Some(self.sequence);
        self.open_due.get_or_insert(now() + OPEN_MS);
        if self.link.is_none() {
            self.start(self.config.preferred);
        } else if self.ready && self.quit_due.is_none() {
            self.flush();
        }
    }
    fn locked(s: &State, env: &Env) -> bool {
        s.settings["locked"] == true || env.private()
    }
    fn start(&mut self, mode: Backend) {
        self.mode = mode;
        self.status = Status::Starting;
        self.open_due = Some(now() + OPEN_MS);
        self.starts += 1;

        match Link::start(self.config, mode, self.wake.clone()) {
            Ok(link) => {
                self.link = Some(link);
                self.config.fault = None;
            }
            Err(_) => {
                self.reset(false);
                self.status = Status::Missing;
            }
        }
    }

    fn reset(&mut self, keep_requests: bool) {
        self.link = None;
        self.pid = 0;
        self.ready = false;
        self.idle_at = None;
        self.quit_due = None;
        self.open_due = None;
        self.reader.invalidate();
        for r in &mut self.routes {
            if !keep_requests {
                r.pending = None;
            }
            r.live = None;
            r.sent = false;
        }
    }
    fn failed(&mut self, graphics: bool) {
        let requested = self.routes.iter().any(|r| r.pending.is_some());
        let retiring = self.quit_due.is_some();
        let missing = self.pid == 0;
        let fallback = !retiring && !missing && self.mode == Backend::Gpu && graphics;
        self.reset(requested);
        if requested && (fallback || retiring) {
            self.start(if fallback {
                Backend::Software
            } else {
                self.config.preferred
            });
        } else {
            for r in &mut self.routes {
                r.pending = None;
            }
            self.status = if retiring {
                Status::Idle
            } else if missing {
                Status::Missing
            } else {
                Status::Exited
            };
        }
    }
    fn post(&self, msg: Command) -> bool {
        self.link.as_ref().is_some_and(|link| link.send(msg))
    }
    fn flush(&mut self) {
        if !self.ready || self.quit_due.is_some() {
            return;
        }
        let mut list = Tool::ALL;
        list.sort_by_key(|t| self.routes[t.index()].pending);
        for tool in list {
            let r = &self.routes[tool.index()];
            if r.sent || r.live.is_some_and(|v| v.closing.is_some()) {
                continue;
            }
            if let Some(request) = r.pending {
                // SAFETY: pass foreground permission only for a user request,
                // only to the PID belonging to this launch's private pipe.
                unsafe {
                    AllowSetForegroundWindow(self.pid);
                }
                if !self.post(Command::Show {
                    tool,
                    request,
                    reduced: self.reduced,
                }) {
                    self.failed(false);
                    return;
                }
                self.routes[tool.index()].sent = true;
            }
        }
    }
    fn active_report(&self) -> Option<Live> {
        self.routes[Tool::Reports.index()]
            .live
            .filter(|w| w.closing.is_none())
    }
    pub fn refresh(&mut self, s: &State, env: &Env) {
        if self.link.is_none() {
            return;
        }
        self.reduced = s.reduced;
        if Self::locked(s, env) {
            self.reset(false);
            self.status = Status::Blocked;
            return;
        }
        let Some(live) = self.active_report() else {
            return;
        };
        let next = s.report_scope(false);
        if self.reader.scope.as_ref() == Some(&next) {
            return;
        }
        let close = self
            .reader
            .scope
            .as_ref()
            .is_some_and(|old| old.revoked_by(&next));
        self.reader.invalidate();
        if close {
            self.routes[Tool::Reports.index()].live = Some(Live {
                closing: Some(now() + DISMISS_MS),
                ..live
            });
            if owned(live.handle, self.pid) {
                // SAFETY: only the current report HWND, never focus or block the island.
                unsafe {
                    ShowWindowAsync(live.handle as _, SW_HIDE);
                }
            }
            if !self.post(Command::Dismiss {
                tool: Tool::Reports,
                window: live.id,
            }) {
                self.failed(false);
            }
        } else {
            let catalog = next.catalog();
            self.reader.scope = Some(next);
            if !self.post(Command::Catalog {
                window: live.id,
                generation: self.reader.generation,
                catalog,
            }) {
                self.failed(false);
            }
        }
    }

    /// Called immediately after the state owner validates a source event.
    pub fn source(&mut self, s: &State, env: &Env, event: &Value) {
        self.refresh(s, env);
        if let Some(message) = self.reader.finish(Some(event), now()) {
            if !self.post(message) {
                self.failed(false);
            }
        }
    }

    fn signal(&mut self, msg: Signal, s: &State, env: &Env, network: Option<&Network>) {
        match msg {
            Signal::Ready { version }
                if !self.ready && version == wire::VERSION && self.pid != 0 =>
            {
                self.ready = true;
                self.flush();
            }
            Signal::Opened {
                tool,
                request,
                window,
                handle,
                backend,
            } => {
                let accepted = backend == self.mode
                    && self.routes[tool.index()].opened(request, window, handle);
                if self.routes.iter().all(|r| r.pending.is_none()) {
                    self.open_due = None;
                }
                if !accepted {
                    return;
                }
                self.status = if backend == Backend::Gpu {
                    Status::Hardware
                } else {
                    Status::Software
                };
                if tool == Tool::Reports {
                    self.refresh(s, env);
                }
            }
            Signal::Closed { tool, window } => {
                let route = &mut self.routes[tool.index()];
                if route.live.is_none_or(|v| v.id != window) {
                    return;
                }
                route.live = None;
                if tool == Tool::Reports {
                    self.reader.invalidate();
                }
                self.flush();
                if self.link.is_some()
                    && self
                        .routes
                        .iter()
                        .all(|r| r.live.is_none() && r.pending.is_none())
                {
                    self.status = Status::Warm;
                    self.idle_at = Some(now() + self.config.idle_ms);
                }
            }
            Signal::Read {
                window,
                generation,
                ticket,
                slot,
            } => {
                self.refresh(s, env);
                if generation != self.reader.generation
                    || self
                        .active_report()
                        .is_none_or(|w| w.id != window || !owned(w.handle, self.pid))
                {
                    return;
                }
                let request_id = Uuid::new_v4().to_string();
                let Some(msg) = self
                    .reader
                    .scope
                    .as_ref()
                    .and_then(|x| x.request(slot, &request_id))
                else {
                    return;
                };
                self.reader.pending = Some(PendingRead {
                    window,
                    generation,
                    ticket,
                    slot,
                    request_id,
                    due: now() + 5000,
                });
                if network.is_none_or(|n| n.send(msg).is_err()) {
                    self.timeout_read();
                }
            }
            Signal::Cancel { window, ticket } => {
                if self
                    .reader
                    .pending
                    .as_ref()
                    .is_some_and(|v| v.window == window && v.ticket == ticket)
                {
                    self.reader.pending = None;
                }
            }
            Signal::Ready { .. } => self.failed(false),
        }
    }

    fn timeout_read(&mut self) {
        if let Some(reply) = self.reader.finish(None, now()) {
            if !self.post(reply) {
                self.failed(false);
            }
        }
    }

    pub fn poll(&mut self, s: &State, env: &Env, network: Option<&Network>) {
        if self.link.is_none() {
            // A privacy transition retires the process. Reflect the restored
            // availability in the tray without recreating any windows.
            if self.status == Status::Blocked && !Self::locked(s, env) {
                self.status = Status::Idle;
            }
            return;
        }
        self.refresh(s, env);
        for _ in 0..32 {
            let Some(event) = self.link.as_ref().and_then(Link::poll) else {
                break;
            };
            match event {
                Event::Started(pid) => self.pid = pid,
                Event::Message(message) => self.signal(message, s, env, network),
                Event::Stopped => {
                    self.failed(true);
                    break;
                }
            }
        }
        let at = now();
        if self
            .routes
            .iter()
            .any(|r| r.live.and_then(|v| v.closing).is_some_and(|d| d <= at))
            || self.quit_due.is_some_and(|t| t <= at)
            || self.open_due.is_some_and(|t| t <= at)
        {
            self.failed(true);
            return;
        }
        if self.reader.pending.as_ref().is_some_and(|p| p.due <= at) {
            self.timeout_read();
        }
        if self.idle_at.is_some_and(|d| d <= at) {
            self.idle_at = None;
            self.quit_due = Some(at + 2000);
            self.status = Status::Closing;
            if !self.post(Command::Quit {}) {
                self.failed(false);
            }
        }
    }

    pub fn next_ms(&self, s: &State) -> Option<f64> {
        self.link.as_ref()?;
        let at = now();
        let internal = [
            self.open_due,
            self.quit_due,
            self.idle_at,
            self.reader.pending.as_ref().map(|v| v.due),
            self.routes[Tool::Reports.index()]
                .live
                .and_then(|v| v.closing),
        ]
        .into_iter()
        .flatten()
        .min()
        .map(|n| n.saturating_sub(at).max(1) as f64);
        internal
            .into_iter()
            .chain(self.active_report().and_then(|_| s.report_expiry()))
            .reduce(f64::min)
    }
    pub fn diagnostics(&self) {
        self.wake
            .diagnostic("Samewave.QA.BusinessPid", self.pid as usize);
        self.wake
            .diagnostic("Samewave.QA.BusinessStarts", self.starts);
        self.wake
            .diagnostic("Samewave.QA.BusinessState", self.status as usize + 1);
        self.wake.diagnostic(
            "Samewave.QA.BusinessWindows",
            self.routes
                .iter()
                .enumerate()
                .filter(|(_, r)| r.live.is_some())
                .fold(0, |n, (i, _)| n | (1 << i)),
        );
        self.wake.diagnostic(
            "Samewave.QA.BusinessPending",
            usize::from(self.reader.pending.is_some()),
        );
    }
}
