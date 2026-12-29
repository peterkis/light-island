//! Windows smoke driver. Window operations require an owned PID and executable.
use anyhow::{bail, ensure, Context, Result};
use serde_json::{json, Value};
use std::{
    fs,
    io::{BufRead, BufReader, Write},
    path::{Path, PathBuf},
    process::{Child, ChildStdout, Command, Stdio},
    ptr::null_mut,
    thread::sleep,
    time::{Duration, Instant},
};
use windows_sys::{
    core::w,
    Win32::{
        Foundation::{CloseHandle, HWND, LPARAM, POINT, RECT},
        System::Threading::{
            OpenProcess, QueryFullProcessImageNameW, PROCESS_QUERY_LIMITED_INFORMATION,
        },
        UI::WindowsAndMessaging::*,
    },
};

const ASK: usize = 1;
const REPORTS: usize = 2;

fn process_path(pid: u32) -> Result<PathBuf> {
    // SAFETY: query-only access. Close the handle even on a failed query.
    unsafe {
        let handle = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
        ensure!(!handle.is_null(), "process unavailable");
        let mut path = vec![0u16; 32768];
        let mut n = path.len() as u32;
        let ok = QueryFullProcessImageNameW(handle, 0, path.as_mut_ptr(), &mut n);
        CloseHandle(handle);
        ensure!(ok != 0, "cannot verify executable");
        Ok(fs::canonicalize(String::from_utf16(&path[..n as usize])?)?)
    }
}
fn owner(h: HWND) -> u32 {
    let mut pid = 0;
    unsafe {
        GetWindowThreadProcessId(h, &mut pid);
    }
    pid
}
fn island() -> HWND {
    unsafe { FindWindowW(w!("Samewave.NativeIsland"), null_mut()) }
}
fn prop(h: HWND, name: &str) -> usize {
    let wide: Vec<_> = name.encode_utf16().chain([0]).collect();
    unsafe { GetPropW(h, wide.as_ptr()) as usize }
}
fn tool(h: HWND, name: &str) -> usize {
    prop(h, &format!("Samewave.Tool.{name}"))
}
fn post(h: HWND, pid: u32, msg: u32, key: usize) -> Result<()> {
    ensure!(
        pid != 0 && owner(h) == pid && unsafe { PostMessageW(h, msg, key, 0) } != 0,
        "window ownership changed"
    );
    Ok(())
}
fn wait(label: &str, mut condition: impl FnMut() -> bool) -> Result<()> {
    let start = Instant::now();
    while !condition() {
        ensure!(
            start.elapsed() < Duration::from_secs(18),
            "timeout: {label}"
        );
        sleep(Duration::from_millis(20));
    }
    Ok(())
}
/// Start the GUI without inheriting any of Cargo's or the shell's handles.
/// Redirecting only stdin/out/err still lets extra pipe handles hold a log open.
pub fn start(dir: &Path, args: &[String]) -> Result<u32> {
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::System::Threading::{
        CreateProcessW, PROCESS_INFORMATION, STARTUPINFOW,
    };
    let exe = dir.join("samewave-island.exe");
    let path: Vec<_> = exe.as_os_str().encode_wide().chain([0]).collect();
    // The image name is absolute and explicit. The GUI accepts single-token
    // options only, so no shell expansion or embedded quoting is required.
    let mut line: Vec<u16> = "samewave-island.exe".encode_utf16().collect();
    for arg in args {
        ensure!(
            arg.starts_with("--")
                && arg
                    .bytes()
                    .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'-' | b'=')),
            "expected one option per argument"
        );
        line.push(b' ' as u16);
        line.extend(arg.encode_utf16());
    }
    line.push(0);
    let startup = STARTUPINFOW {
        cb: size_of::<STARTUPINFOW>() as u32,
        ..Default::default()
    };
    let mut process = PROCESS_INFORMATION::default();
    // SAFETY: both strings are terminated, the command buffer is writable,
    // and the handles on success are owned by this caller and released once.
    unsafe {
        if CreateProcessW(
            path.as_ptr(),
            line.as_mut_ptr(),
            null_mut(),
            null_mut(),
            0,
            0,
            null_mut(),
            null_mut(),
            &startup,
            &mut process,
        ) == 0
        {
            return Err(std::io::Error::last_os_error().into());
        }
        CloseHandle(process.hThread);
        CloseHandle(process.hProcess);
    }
    Ok(process.dwProcessId)
}

pub fn stop(dir: &Path) -> Result<()> {
    let h = island();
    if h.is_null() {
        return Ok(());
    }
    let pid = owner(h);
    ensure!(
        process_path(pid)? == fs::canonicalize(dir.join("samewave-island.exe"))?,
        "island belongs to a different installation"
    );
    post(h, pid, WM_CLOSE, 0)?;
    wait("graceful island exit", || owner(h) != pid)
}
fn find_tool(pid: u32, kind: usize) -> HWND {
    struct Search {
        pid: u32,
        kind: usize,
        found: HWND,
    }
    unsafe extern "system" fn visit(h: HWND, data: LPARAM) -> i32 {
        // SAFETY: EnumWindows calls synchronously on this thread.
        let s = &mut *(data as *mut Search);
        if owner(h) == s.pid && IsWindowVisible(h) != 0 && tool(h, "Kind") == s.kind {
            s.found = h;
            return 0;
        }
        1
    }
    let mut s = Search {
        pid,
        kind,
        found: null_mut(),
    };
    unsafe {
        EnumWindows(Some(visit), (&raw mut s) as LPARAM);
    }
    s.found
}
fn exposed(h: HWND) -> bool {
    let mut rect = RECT::default();
    unsafe {
        if GetWindowRect(h, &mut rect) == 0 {
            return false;
        }
        let mid = POINT {
            x: (rect.left + rect.right) / 2,
            y: (rect.top + rect.bottom) / 2,
        };
        GetAncestor(WindowFromPoint(mid), GA_ROOT) == h
    }
}

/// Compare the installed physical hit region with the top-level window at
/// three interior sample points. An occluder can cover a correct region.
fn hit_probe(h: HWND) -> Result<(usize, usize)> {
    use windows_sys::Win32::Graphics::Gdi::*;
    let mut rect = RECT::default();
    // SAFETY: this temporary region is owned by the probe, never installed.
    unsafe {
        ensure!(GetWindowRect(h, &mut rect) != 0);
        let r = CreateRectRgn(0, 0, 0, 0);
        ensure!(!r.is_null());
        let mut bounds = RECT::default();
        let valid = GetWindowRgn(h, r) > 1 && GetRgnBox(r, &mut bounds) > 1;
        let mut matched = 0;
        let mut inside = 0;
        if valid {
            let y = (bounds.top + bounds.bottom) / 2;
            for part in [1, 2, 3] {
                let x = bounds.left + (bounds.right - bounds.left) * part / 4;
                if PtInRegion(r, x, y) == 0 {
                    continue;
                }
                inside += 1;
                let at = POINT {
                    x: x + rect.left,
                    y: y + rect.top,
                };
                if GetAncestor(WindowFromPoint(at), GA_ROOT) == h {
                    matched += 1
                }
            }
        }
        DeleteObject(r);
        Ok((inside, matched))
    }
}

struct Owned(Child);
impl Drop for Owned {
    fn drop(&mut self) {
        if self.0.try_wait().ok().flatten().is_none() {
            let _ = self.0.kill();
            let _ = self.0.wait();
        }
    }
}
struct Fixture {
    process: Owned,
    output: BufReader<ChildStdout>,
    port: u16,
}
impl Fixture {
    fn new(dir: &Path) -> Result<Self> {
        let mut process = Owned(
            Command::new(dir.join("samewave-mock.exe"))
                .arg("--port=0")
                .stdin(Stdio::piped())
                .stdout(Stdio::piped())
                .spawn()?,
        );
        let mut output = BufReader::new(process.0.stdout.take().unwrap());
        let mut line = String::new();
        output.read_line(&mut line)?;
        let port = serde_json::from_str::<Value>(&line)?["listening"]
            .as_u64()
            .context("missing port")? as u16;
        ensure!(port > 0);
        Ok(Self {
            process,
            output,
            port,
        })
    }
    fn send(&mut self, value: Value) -> Result<()> {
        writeln!(self.process.0.stdin.as_mut().unwrap(), "{value}")?;
        let mut line = String::new();
        self.output.read_line(&mut line)?;
        ensure!(
            serde_json::from_str::<Value>(&line)?["accepted"] == true,
            "mock command rejected"
        );
        sleep(Duration::from_millis(120));
        Ok(())
    }
    fn finish(mut self) -> Result<()> {
        drop(self.process.0.stdin.take());
        wait("fixture EOF", || {
            self.process
                .0
                .try_wait()
                .ok()
                .flatten()
                .is_some_and(|s| s.success())
        })
    }
}

struct Probe {
    app: Owned,
    h: HWND,
    host: PathBuf,
    backend: usize,
}
impl Probe {
    fn new(dir: &Path, port: u16, mode: &str) -> Result<Self> {
        ensure!(
            island().is_null(),
            "stop your existing island before desktop QA"
        );
        let mut launch = Command::new(dir.join("samewave-island.exe"));
        launch
            .args(["--qa-native", "--business-idle-ms=800", "--effects=liquid"])
            .env_remove("ISLAND_DEMO_URL")
            .env("ISLAND_DEMO_PORT", port.to_string());
        let (renderer, backend) = match mode {
            "cpu" => {
                launch.arg("--business-renderer=cpu");
                (2, 2)
            }
            "gpu" => {
                launch.arg("--renderer=gpu");
                (1, 1)
            }
            "device-loss" => {
                launch
                    .args(["--renderer=auto", "--qa-device-loss", "--qa-business-loss"])
                    .env_remove("ISLAND_DEMO_PORT");
                (1, 1)
            }
            "fallback" => {
                launch.args([
                    "--renderer=auto",
                    "--qa-no-device",
                    "--qa-business-no-device",
                ]);
                (3, 2)
            }
            _ => bail!("unknown backend"),
        };
        let app = Owned(launch.spawn()?);
        wait("owned island", || owner(island()) == app.0.id())?;
        let p = Self {
            app,
            h: island(),
            host: fs::canonicalize(dir.join("samewave-business.exe"))?,
            backend,
        };
        p.expect("Renderer", renderer)?;
        p.expect("Online", if port == 0 { 2 } else { 1 })?;
        ensure!(
            p.qa("BusinessStarts") == 0 && p.qa("BusinessPid") == 0,
            "eager business host"
        );
        if renderer == 1 {
            wait("hardware frames", || p.qa("GpuFrames") > 0)?;
        }
        let mut hit = (0, 0);
        wait("installed region", || {
            hit = hit_probe(p.h).unwrap_or_default();
            hit.0 > 0
        })?;
        println!(
            "{}",
            json!({"mode":mode,"islandRenderer":renderer,"hotkeys":p.qa("Hotkeys"),"source":port!=0,"eager":false,"insideRegion":hit.0,"topAtPoint":hit.1})
        );
        Ok(p)
    }
    fn qa(&self, key: &str) -> usize {
        prop(self.h, &format!("Samewave.QA.{key}"))
    }
    fn expect(&self, key: &str, value: usize) -> Result<()> {
        wait(key, || self.qa(key) == value)
            .with_context(|| format!("expected {key}={value}, saw {}", self.qa(key)))
    }
    fn pid(&self) -> u32 {
        self.qa("BusinessPid") as u32
    }
    fn open(&self, kind: usize) -> Result<HWND> {
        post(self.h, self.app.0.id(), WM_COMMAND, 6 + kind)?;
        self.opened(kind)
    }
    fn opened(&self, kind: usize) -> Result<HWND> {
        wait("business window", || self.qa("BusinessWindows") & kind != 0)?;
        let pid = self.pid();
        ensure!(
            process_path(pid)? == self.host,
            "unverified business process"
        );
        let mut h = null_mut();
        wait("visible owned window", || {
            h = find_tool(pid, kind);
            !h.is_null() && tool(h, "Renderer") == self.backend
        })?;
        Ok(h)
    }
    fn close(&self, h: HWND, kind: usize) -> Result<()> {
        post(h, self.pid(), WM_CLOSE, 0)?;
        self.gone(h, kind)
    }
    fn gone(&self, h: HWND, kind: usize) -> Result<()> {
        wait("window disposed", || {
            self.qa("BusinessWindows") & kind == 0 && unsafe { IsWindow(h) } == 0
        })
    }
    fn finish(mut self) -> Result<()> {
        self.expect("BusinessPid", 0)?;
        ensure!(self.h == island(), "main HWND changed");
        post(self.h, self.app.0.id(), WM_CLOSE, 0)?;
        wait("app exit", || {
            self.app
                .0
                .try_wait()
                .ok()
                .flatten()
                .is_some_and(|s| s.success())
        })
    }
}
fn catalog(p: &Probe, source: usize, rows: usize) -> Result<HWND> {
    let h = p.open(REPORTS)?;
    wait("catalog", || {
        tool(h, "Source") == source && tool(h, "Rows") == rows
    })
    .with_context(|| {
        format!(
            "expected {source}/{rows}, got {}/{}",
            tool(h, "Source"),
            tool(h, "Rows")
        )
    })?;
    ensure!(tool(h, "Items") == 0 && (source != 3 || tool(h, "Protected") == 1));
    Ok(h)
}
fn audit_modules(pid: u32) -> Result<usize> {
    use windows_sys::Win32::{Foundation::INVALID_HANDLE_VALUE, System::Diagnostics::ToolHelp::*};
    let mut count = 0;
    let mut retired = false;
    // SAFETY: only enumerate a fixture process by its caller-verified PID.
    // Persist aggregate counts, never the user's module paths or identifiers.
    unsafe {
        let list = CreateToolhelp32Snapshot(TH32CS_SNAPMODULE | TH32CS_SNAPMODULE32, pid);
        ensure!(
            list != INVALID_HANDLE_VALUE,
            "cannot inspect product modules"
        );
        let mut module = MODULEENTRY32W {
            dwSize: size_of::<MODULEENTRY32W>() as u32,
            ..Default::default()
        };
        let mut more = Module32FirstW(list, &mut module);
        while more != 0 {
            let end = module
                .szModule
                .iter()
                .position(|&x| x == 0)
                .unwrap_or(module.szModule.len());
            let name = String::from_utf16_lossy(&module.szModule[..end]).to_ascii_lowercase();
            retired |= name.contains("webview2")
                || matches!(
                    name.as_str(),
                    "node.dll" | "libnode.dll" | "node.exe" | "msedge.dll" | "libcef.dll"
                );
            count += 1;
            more = Module32NextW(list, &mut module);
        }
        CloseHandle(list);
    }
    ensure!(
        count > 0 && !retired,
        "unexpected browser runtime or missing module snapshot"
    );
    Ok(count)
}
fn local(dir: &Path, mode: &str, input_mode: Option<&str>) -> Result<()> {
    let p = Probe::new(dir, 0, mode)?;
    if input_mode == Some("--messages") && p.qa("Hotkeys") & 1 != 0 {
        post(p.h, p.app.0.id(), WM_HOTKEY, 0x531)?;
        wait("island shortcut route", || matches!(p.qa("Scene"), 4 | 5))?;
        post(p.h, p.app.0.id(), WM_COMMAND, 2)?;
        wait("collapse", || matches!(p.qa("Scene"), 1 | 2))?;
        ensure!(p.qa("BusinessStarts") == 0 && island() == p.h);
        println!("{}", json!({"mode":mode,"islandShortcutMessage":true}));
    }
    let ask = p.open(ASK)?;
    let pid = p.pid();
    let first = tool(ask, "Window");
    ensure!(first > 0 && tool(ask, "Input") == 0);
    let h = catalog(&p, 2, 1200)?;
    ensure!(p.pid() == pid && p.qa("BusinessWindows") == 3);
    let exposed = exposed(h);
    let island_modules = audit_modules(p.app.0.id())?;
    let host_modules = audit_modules(pid)?;
    p.close(h, REPORTS)?;
    ensure!(p.open(ASK)? == ask);
    let desktop_input = if input_mode.is_some() && mode != "fallback" {
        input::exercise(&p, ask, input_mode == Some("--input"))?
    } else {
        false
    };
    p.close(ask, ASK)?;
    let second = p.open(ASK)?;
    ensure!(
        p.pid() == pid
            && tool(second, "Input") == 0
            && tool(second, "Output") == 0
            && tool(second, "Window") != first,
        "stale session or missing warm reuse"
    );
    p.close(second, ASK)?;
    p.finish()?;
    println!(
        "{}",
        json!({"mode":mode,"modules":[island_modules,host_modules],"shared":true,"samples":1200,"warm":true,"retired":true,"reportExposed":exposed,"inputMode":input_mode,"inputFlow":desktop_input})
    );
    Ok(())
}
fn live(dir: &Path, mock: &Path, mode: &str) -> Result<()> {
    let mut source = Fixture::new(mock)?;
    let p = Probe::new(dir, source.port, mode)?;
    let ask = p.open(ASK)?;
    let pid = p.pid();
    sleep(Duration::from_millis(350));
    let foreground = unsafe { GetForegroundWindow() };
    let first_publish =
        json!({"type":"clinical:scenario","scenario":"S04","labVariant":"baseline"});
    source.send(first_publish)?;
    sleep(Duration::from_millis(320));
    ensure!(
        unsafe { GetForegroundWindow() } == foreground,
        "foreground changed during notification"
    );
    println!(
        "{}",
        json!({"mode":mode,"notificationKeptForeground":true,"askWasForeground":foreground==ask})
    );
    source.send(json!({"type":"experiment:dispatch","action":{"kind":"personal","command":"start","duration":300000}}))?;
    p.expect("Timer", 2)?;
    let deadline = p.qa("Deadline");
    ensure!(deadline > 0);
    let fixtures: Value = serde_json::from_str(include_str!("../../shared/source-contract.json"))?;
    let identity = &fixtures
        .as_array()
        .unwrap()
        .iter()
        .find(|v| v["name"] == "report-baseline")
        .unwrap()["snapshot"]["activities"][0]["identity"];
    let publish = json!({"type":"clinical:scenario","scenario":"S04","labVariant":"baseline"});
    for action in [
        "delete",
        "revision",
        "privacy",
        "withdraw",
        "role",
        "disconnect",
    ] {
        source.send(json!({"type":"clinical:reset"}))?;
        source.send(publish.clone())?;
        let h = catalog(&p, 3, 1)?;
        if action == "disconnect" {
            break;
        }
        let cmd = match action {
            "delete" | "withdraw" => {
                json!({"type":format!("clinical:{action}"),"identity":identity})
            }
            "revision" => publish.clone(),
            "privacy" => json!({"type":"clinical:configure","settings":{"privacy":true}}),
            _ => json!({"type":"clinical:configure","settings":{"role":"none"}}),
        };
        source.send(cmd)?;
        p.gone(h, REPORTS)
            .with_context(|| format!("invalidation: {action}"))?;
        p.expect("BusinessPending", 0)?;
        ensure!(p.qa("Deadline") == deadline && p.pid() == pid && owner(ask) == pid);
        if action == "delete" {
            for _ in 0..2 {
                p.close(catalog(&p, 3, 0)?, REPORTS)?;
            }
        }
        println!(
            "{}",
            json!({"mode":mode,"invalidation":action,"timerUnchanged":true})
        );
    }
    let h = find_tool(pid, REPORTS);
    source.finish()?;
    p.expect("Online", 2)?;
    p.gone(h, REPORTS)?;
    p.close(catalog(&p, 4, 0)?, REPORTS)?;
    ensure!(p.qa("Deadline") == deadline && p.pid() == pid);
    p.close(ask, ASK)?;
    p.finish()?;
    println!(
        "{}",
        json!({"mode":mode,"disconnectBlocked":true,"emptyReopen":true,"retired":true})
    );
    Ok(())
}
fn device_loss(dir: &Path) -> Result<()> {
    let mut p = Probe::new(dir, 0, "device-loss")?;
    let original = p.h;
    // The first rich panel triggers a synthetic DXGI device removal after
    // the initial hardware frame. The existing HWND must survive the retry.
    post(original, p.app.0.id(), WM_COMMAND, 1)?;
    p.expect("Renderer", 3)?;
    ensure!(island() == original && p.qa("GpuFailure") != 0 && p.qa("GpuFrames") > 0);
    post(original, p.app.0.id(), WM_COMMAND, 2)?;
    let ask = p.open(ASK)?;
    let first = p.pid();
    p.backend = 2;
    // The helper exits during the second Show. Retry that request once and
    // never restore the old tool or its session.
    let report = catalog(&p, 2, 1200)?;
    ensure!(p.pid() != first && p.qa("BusinessStarts") == 2 && p.qa("BusinessWindows") == REPORTS);
    ensure!(owner(ask) != first && island() == original);
    p.close(report, REPORTS)?;
    p.finish()?;
    println!(
        "{}",
        json!({"lossAfterHardwareFrame":true,"stableHwnd":true,"businessRestarted":true,"oldSessionRestored":false})
    );
    Ok(())
}

pub fn smoke(dir: &Path, mock: &Path, input_mode: Option<&str>) -> Result<()> {
    use windows_sys::Win32::UI::HiDpi::*;
    // The short-lived probe needs physical screen coordinates.
    unsafe {
        SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
    }
    if input_mode == Some("--input") {
        input::idle()?;
    }
    for mode in ["cpu", "gpu", "fallback"] {
        local(dir, mode, input_mode)?;
        if mode != "fallback" {
            live(dir, mock, mode)?;
        }
    }
    device_loss(dir)
}

mod input;
