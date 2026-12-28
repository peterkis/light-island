# /// script
# requires-python = ">=3.11"
# dependencies = ["pillow>=10", "psutil>=6"]
# ///
"""Windows-only, finite desktop witness for the native island and synthetic workbench.

Run with a fresh directory after building the desktop apps, on an idle desktop:
    uv run scripts/qa-native-rust.py --output evidence/native-rust-YYYYMMDD/run-01

Only the new processes are controlled. No browser debugging port is required.
Use qa-hybrid.py separately to exercise the on-demand business host.
"""
import argparse
import base64
from contextlib import closing
import ctypes as C
from ctypes import wintypes as W
import hashlib
import http.client
import json
import os
from pathlib import Path
import socket
import subprocess
import sys
import time
import tkinter as tk

import psutil
from PIL import Image, ImageChops, ImageGrab


ROOT = Path(__file__).resolve().parents[1]
APPS = ("samewave-island.exe", "samewave-island-legacy.exe", "samewave-workbench.exe", "samewave-business.exe")
USER = C.windll.user32
USER.SetProcessDpiAwarenessContext(C.c_void_p(-4))
USER.FindWindowW.argtypes = [W.LPCWSTR, W.LPCWSTR]
USER.FindWindowW.restype = W.HWND
USER.GetWindowThreadProcessId.argtypes = [W.HWND, C.POINTER(W.DWORD)]
USER.GetWindowRect.argtypes = [W.HWND, C.POINTER(W.RECT)]
USER.GetWindowLongW.argtypes = [W.HWND, C.c_int]
USER.GetWindow.argtypes = [W.HWND, W.UINT]
USER.GetWindow.restype = W.HWND
USER.ShowWindowAsync.argtypes = [W.HWND, C.c_int]
USER.IsWindowVisible.argtypes = [W.HWND]
USER.GetPropW.argtypes = [W.HWND, W.LPCWSTR]
USER.GetPropW.restype = W.HANDLE
USER.GetDpiForWindow.argtypes = [W.HWND]
USER.GetAncestor.argtypes = [W.HWND, W.UINT]
USER.GetAncestor.restype = W.HWND
USER.WindowFromPoint.argtypes = [W.POINT]
USER.WindowFromPoint.restype = W.HWND
USER.GetForegroundWindow.restype = W.HWND
USER.SetForegroundWindow.argtypes = [W.HWND]
USER.SetWindowPos.argtypes = [W.HWND, W.HWND, C.c_int, C.c_int, C.c_int, C.c_int, W.UINT]
USER.PostMessageW.argtypes = [W.HWND, W.UINT, W.WPARAM, W.LPARAM]
ENUM = C.WINFUNCTYPE(W.BOOL, W.HWND, W.LPARAM)


class Mouse(C.Structure):
    _fields_ = [("x", W.LONG), ("y", W.LONG), ("data", W.DWORD),
                ("flags", W.DWORD), ("time", W.DWORD), ("extra", C.c_size_t)]


class Keyboard(C.Structure):
    _fields_ = [("vk", W.WORD), ("scan", W.WORD), ("flags", W.DWORD),
                ("time", W.DWORD), ("extra", C.c_size_t)]


class Payload(C.Union):
    _fields_ = [("mouse", Mouse), ("keyboard", Keyboard)]


class Input(C.Structure):
    _fields_ = [("kind", W.DWORD), ("data", Payload)]


USER.SendInput.argtypes = [W.UINT, C.POINTER(Input), C.c_int]
USER.SendInput.restype = W.UINT
USER.PrintWindow.argtypes = [W.HWND, W.HDC, W.UINT]
USER.GetWindowRgn.argtypes = [W.HWND, W.HANDLE]
GDI = C.windll.gdi32
GDI.CreateCompatibleDC.argtypes = [W.HDC]
GDI.CreateCompatibleDC.restype = W.HDC
GDI.CreateDIBSection.argtypes = [W.HDC, C.c_void_p, W.UINT, C.POINTER(C.c_void_p), W.HANDLE, W.DWORD]
GDI.CreateDIBSection.restype = W.HBITMAP
GDI.SelectObject.argtypes = [W.HDC, W.HANDLE]
GDI.SelectObject.restype = W.HANDLE
GDI.CreateRectRgn.restype = W.HANDLE
GDI.PtInRegion.argtypes = [W.HANDLE, C.c_int, C.c_int]
GDI.DeleteObject.argtypes = [W.HANDLE]
GDI.DeleteDC.argtypes = [W.HDC]


def require(condition, reason):
    if not condition:
        raise AssertionError(reason)


def wait(name, probe, seconds=10, *, interval=.035):
    end = time.monotonic() + seconds
    while time.monotonic() < end:
        value = probe()
        if value:
            return value
        time.sleep(interval)
    raise TimeoutError(name)


def sha(path):
    with path.open("rb") as f:
        return hashlib.file_digest(f, "sha256").hexdigest()


def owner(hwnd):
    pid = W.DWORD()
    USER.GetWindowThreadProcessId(hwnd, C.byref(pid))
    return pid.value


def windows(pid):
    result = []

    @ENUM
    def visit(h, _):
        if owner(h) == pid and USER.GetWindowTextLengthW(h) and not USER.GetWindow(h, 4):
            result.append(h)
        return True

    USER.EnumWindows(visit, 0)
    return result


def listeners(port):
    return {row.pid for row in psutil.net_connections(kind="tcp4")
            if row.status == psutil.CONN_LISTEN and row.laddr.port == port}


def applications():
    return [p.pid for p in psutil.process_iter(["name"]) if (p.info["name"] or "").lower() in APPS]


class SessionState(C.Structure):
    # Prefix of WTSINFOEXW on Windows x64. WTSINFOEX_LEVEL1_W is aligned
    # on eight bytes. Do not read or log any names, sessions or user data.
    _fields_ = [("level", W.DWORD), ("padding", W.DWORD), ("session_id", W.DWORD),
                ("state", C.c_int), ("flags", W.LONG)]


def desktop_ready():
    wts = C.windll.wtsapi32
    buf, count = C.c_void_p(), W.DWORD()
    if not wts.WTSQuerySessionInformationW(None, W.DWORD(-1), 25, C.byref(buf), C.byref(count)):
        return False
    try:
        if C.sizeof(C.c_void_p) != 8 or not buf.value or count.value < C.sizeof(SessionState):
            return False
        status = SessionState.from_address(buf.value)
        # WTSActive and WTS_SESSIONSTATE_UNLOCK. Never handle credentials,
        # simulate unlocking the machine or act on a presentation desktop.
        mode = C.c_int()
        return (status.level == 1 and status.state == 0 and status.flags == 1
                and C.windll.shell32.SHQueryUserNotificationState(C.byref(mode)) >= 0
                and mode.value not in (1, 2, 3, 4, 6) and bool(USER.GetForegroundWindow()))
    finally:
        wts.WTSFreeMemory(buf)


def cursor():
    p = W.POINT()
    require(USER.GetCursorPos(C.byref(p)), "No interactive desktop")
    return p.x, p.y


def hit(x, y):
    return USER.GetAncestor(USER.WindowFromPoint(W.POINT(x, y)), 2)


def rect(h):
    r = W.RECT()
    require(USER.GetWindowRect(h, C.byref(r)), "Lost native window")
    return [r.left, r.top, r.right, r.bottom]


def expected_backend(renderer, *, after_interaction=False):
    if renderer in ("default", "cpu"):
        return 2
    if renderer == "no-device" or (after_interaction and renderer in ("device-loss", "pill-loss", "host-loss")):
        return 3
    require(renderer in ("gpu", "auto", "device-loss", "pill-loss", "host-loss"), "Unknown backend mode")
    return 1


class Run:
    def __init__(self, out, port, owned_hwnd=False, renderer="auto", liquid=False):
        self.out, self.port = out, port
        self.renderer = renderer
        self.liquid = liquid
        self.owned_hwnd = owned_hwnd
        self.live = {}
        animations = W.BOOL()
        query_ok = bool(USER.SystemParametersInfoW(0x1042, 0, C.byref(animations), 0))
        self.report = dict(status="SETUP_FAILURE", port=port, launches=[], checks=[],
                           time=time.strftime("%Y-%m-%dT%H:%M:%S%z"), windows=sys.getwindowsversion().build,
                           command=sys.argv, scriptSHA256=sha(Path(__file__)),
                           displayPx=[USER.GetSystemMetrics(0), USER.GetSystemMetrics(1)],
                           motion=dict(preference="full", windowsQueryOk=query_ok,
                                       windowsAnimations=query_ok and bool(animations.value),
                                       media="N/A for Win32"),
                           exclusions=["DWM frame delivery", "other DPI and monitor configurations",
                                       "touch", "screen readers", "production sources"])
        self.report["capture"] = "PrintWindow + GetWindowRgn" if owned_hwnd else "synthetic screen plate"
        self.report["renderer"] = renderer
        self.report["liquid"] = liquid
        if owned_hwnd:
            self.report["exclusions"].extend(["desktop RGB", "desktop hover and edge pixels",
                                               "displayed transition widths"])
            self.report["desktopPixels"] = "NOT_RUN; PrintWindow loses alpha"
        temp = out / "temp"
        self.env = dict(os.environ, TEMP=str(temp), TMP=str(temp),
                        APPDATA=str(temp / "roaming"), LOCALAPPDATA=str(temp / "local"),
                        ISLAND_DEMO_PORT=str(port), ISLAND_DEMO_URL=f"ws://127.0.0.1:{port}/events")
        self.preference = temp / "roaming/local.samewave.island.prototype/motion-preference.json"
        self.preference.parent.mkdir(parents=True)
        (temp / "local").mkdir()

    def save(self):
        (self.out / "results.json").write_text(json.dumps(self.report, indent=2), encoding="utf-8")

    def passed(self, name, **evidence):
        self.report["checks"].append(dict(name=name, **evidence))
        self.save()
        print("PASS", name, flush=True)

    def start(self, kind, motion="full", *, business_flags=()):
        exe = ROOT / f"dist/desktop/samewave-{kind}.exe"
        flags = ["--qa-native"] if kind == "island" else ["--qa-control"]
        if kind == "island":
            flags.extend(business_flags)
            if self.liquid:
                flags.append("--effects=liquid")
            if self.renderer in ("gpu", "cpu", "auto"):
                flags.append("--renderer=" + self.renderer)
            elif self.renderer in ("no-device", "device-loss", "pill-loss", "host-loss"):
                flags.append("--renderer=auto")
                flags.append("--qa-" + self.renderer)
        require(kind not in self.live, f"Duplicate {kind} launch")
        record = dict(executable=str(exe), sha256=sha(exe), flags=flags)
        if kind == "island":
            self.preference.write_text(json.dumps(motion), encoding="utf-8")
            record["preference"] = motion
        startup = subprocess.STARTUPINFO()
        startup.dwFlags = subprocess.STARTF_USESHOWWINDOW
        startup.wShowWindow = subprocess.SW_HIDE
        p = psutil.Popen([str(exe), *flags], env=self.env, cwd=ROOT, startupinfo=startup)
        self.live[kind] = (p, record)
        record.update(pid=p.pid, created=p.create_time(), parent=p.ppid())
        self.report["launches"].append(record)
        self.save()
        self.verify(kind)
        if kind == "island":
            self.h = wait("native HWND", lambda: USER.FindWindowW("Samewave.NativeIsland", "Samewave Island"))
            require(owner(self.h) == p.pid, "Island HWND ownership mismatch")
            self.await_qa("Scene", 1)
            self.await_qa("Motion", 1 if motion == "full" else 2)
            expected = expected_backend(self.renderer)
            self.await_qa("Renderer", expected)
            record["initialRenderer"] = self.qa("Renderer")
            record["initialGpuFrames"] = self.qa("GpuFrames")
            if expected == 1:
                require(record["initialGpuFrames"] > 0, "Missing successful hardware present")
                require(self.qa("GpuiFrames") > 0, "No GPUI body was drawn on the island window")
            if self.renderer == "no-device":
                require(self.qa("GpuFailure") == 0x887A0004, "Unexpected fallback reason")
        else:
            def workbench():
                return next((h for h in windows(p.pid) if rect(h)[2] - rect(h)[0] >= 500), None)
            record["hwnd"] = wait("workbench HWND", workbench, 20)
            USER.ShowWindowAsync(record["hwnd"], 0)
        children = p.children(recursive=True)
        record["children"] = [c.as_dict(attrs=["name", "pid", "ppid", "create_time"]) for c in children]
        if kind == "island":
            require(not children, "Unexpected child process under pure Rust island")

    def verify(self, kind):
        p, record = self.live[kind]
        require(p.poll() is None and p.is_running() and p.create_time() == record["created"]
                and p.ppid() == os.getpid() and Path(p.exe()) == Path(record["executable"]),
                f"{kind} process identity changed")
        return p

    def stop(self, kind, crash=False):
        p = self.verify(kind)
        record = self.live[kind][1]
        require(sha(Path(p.exe())) == record["sha256"], f"{kind} executable changed")
        children = p.children(recursive=True)
        record["beforeShutdown"] = [c.as_dict(attrs=["name", "pid", "ppid", "create_time"]) for c in children]
        if kind == "island":
            require(not children, "Unexpected island descendants before shutdown")
            record["endRenderer"] = self.qa("Renderer")
            record["gpuFrames"] = self.qa("GpuFrames")
            record["gpuiBodies"] = self.qa("GpuiFrames")
            record["filterFrames"] = self.qa("FilterFrames")
            record["gpuFailure"] = self.qa("GpuFailure")
        if crash:
            p.terminate()
        else:
            h = self.h if kind == "island" else record["hwnd"]
            require(owner(h) == p.pid and USER.PostMessageW(h, 0x10, 0, 0), "WM_CLOSE failed")
        code = p.wait(timeout=12)
        del self.live[kind]
        record.update(exitCode=code, shutdown="forced crash test" if crash else "WM_CLOSE")
        require(crash or code == 0, f"{kind} exit code {code}")
        _, alive = psutil.wait_procs(children, timeout=5)
        record["survivingChildren"] = [c.pid for c in alive]
        require(not alive, "Owned children still active")

    def cleanup(self):
        for kind in list(self.live):
            try:
                self.stop(kind)
            except Exception as exc:
                self.report.setdefault("cleanupIssues", []).append(str(exc))
                if kind in self.live and self.live[kind][0].poll() is None:
                    p = self.verify(kind)
                    p.terminate()
                    self.live[kind][1].update(exitCode=p.wait(timeout=10), shutdown="forced cleanup")
        self.report.update(remainingApps=applications(), remainingListeners=list(listeners(self.port)))

    def qa(self, key):
        require(owner(self.h) == self.live["island"][0].pid, "Island PID changed")
        return USER.GetPropW(self.h, "Samewave.QA." + key) or 0

    def await_qa(self, key, value, seconds=10, *, interval=.035):
        try:
            wait(f"{key} == {value}", lambda: self.qa(key) == value, seconds, interval=interval)
        except TimeoutError:
            self.report["observed"] = {k: self.qa(k) for k in
                                       ["Online", "Motion", "Scene", "Lab", "Report", "Settled",
                                        "Timer", "Reentry"]}
            raise

    def request(self, command=None):
        app = self.verify("workbench")
        require(listeners(self.port) == {app.pid}, "Workbench no longer owns source")
        with closing(http.client.HTTPConnection("127.0.0.1", self.port, timeout=3)) as conn:
            if command:
                conn.request("POST", "/api/push", json.dumps(command), {"Content-Type":"application/json"})
            else:
                conn.request("GET", "/api/health")
            response = conn.getresponse()
            require(response.status == (202 if command else 200), f"HTTP {response.status}")
            result = json.load(response)
            if command:
                require(result.get("accepted") and result.get("prototypeOnly"), "QA command rejected")
            else:
                require(result.get("name") == "samewave-workbench" and result.get("protocolVersion") == 2,
                        "Unexpected workbench health")
            return result

    def send(self, kind, **fields):
        self.request(dict(type="clinical:" + kind, **fields))

    def launch_service(self):
        require(not listeners(self.port), "Source port occupied")
        self.start("workbench")
        pid = self.live["workbench"][0].pid
        wait("workbench listener ownership", lambda: listeners(self.port) == {pid})
        self.live["workbench"][1]["listenerPid"] = pid
        return self.request()["sourceSessionId"]

    def connected(self):
        self.await_qa("Online", 1, 30)
        peers = self.request()["clients"]
        require(sum(p["role"] == "island" for p in peers) == 1, "Expected one desktop client")

    def deadline(self):
        self.await_qa("Timer", 2)
        ms = self.qa("Deadline")
        require(ms > time.time() * 1000, "Timer not running")
        return ms

    def lifecycle(self):
        self.start("island")
        self.await_qa("Online", 2)
        self.passed("standalone island without workbench")
        session = self.launch_service()
        self.connected()
        self.passed("island first, workbench joins")
        self.report["status"] = "RED"
        try:
            with Witness(self) as screen:
                screen.exercise()
        except (AssertionError, TimeoutError) as exc:
            self.report["screenFailure"] = str(exc)
            self.save()
            # The socket lifecycle can still be tested without sending any more input.
            self.send("reset")
            if self.qa("Timer") != 2:
                self.send("personal", command="start", duration=300000)
        deadline = self.deadline()
        for crash in (False, True):
            self.stop("workbench", crash)
            self.await_qa("Online", 2)
            require(not listeners(self.port) and self.deadline() == deadline, "Timer changed on disconnect")
            fresh = self.launch_service()
            self.connected()
            require(fresh != session and self.deadline() == deadline, "Invalid restart or timer changed")
            session = fresh
            self.passed("source reconnect preserves deadline", crash=crash)
        self.stop("island")
        require(self.request()["sourceSessionId"] == session, "Island exit affected workbench")
        self.passed("standalone workbench after island exit")
        self.start("island", motion="reduced")
        self.connected()
        self.await_qa("Timer", 1)
        self.await_qa("Motion", 2)
        self.passed("workbench first, fresh island has no previous timer, saved reduced applies")
        self.stop("island")
        self.stop("workbench")
        with socket.socket() as reserved:
            reserved.bind(("127.0.0.1", self.port))
            reserved.listen()
            self.start("workbench")
            reserved.settimeout(2)
            try:
                peer, _ = reserved.accept()
                peer.close()
                raise AssertionError("Offline workbench contacted another listener")
            except TimeoutError:
                pass
            self.verify("workbench")
            require(listeners(self.port) == {os.getpid()}, "Collision listener unexpectedly replaced")
            self.stop("workbench")
            self.passed("occupied port remains with fixture, no preview connection for 2 seconds")
            self.start("island")
            reserved.settimeout(8)
            peer, _ = reserved.accept()
            with peer:
                peer.settimeout(3)
                request = b""
                while b"\r\n\r\n" not in request:
                    part = peer.recv(4096)
                    require(part and len(request) < 4096, "Missing WS handshake")
                    request += part
                key = next(s.split(": ", 1)[1] for s in request.decode("ascii").splitlines()
                           if s.lower().startswith("sec-websocket-key:"))
                accept = base64.b64encode(hashlib.sha1((key+"258EAFA5-E914-47DA-95CA-C5AB0DC85B11").encode()).digest())
                peer.sendall(b"HTTP/1.1 101 Switching Protocols\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Accept: " + accept + b"\r\n\r\n")
                hello = b'{"type":"transport:hello","protocolVersion":1,"sourceSessionId":"old"}'
                peer.sendall(bytes([129, len(hello)]) + hello)
                self.await_qa("Online", 3)
            self.stop("island")
            self.passed("incompatible workbench rejected")
        if "screenFailure" in self.report:
            raise AssertionError(self.report["screenFailure"])


class Witness:
    """Synthetic backing plate. Only send input at verified, owned points."""

    def __init__(self, run):
        self.run = run
        self.h = run.h
        self.s = USER.GetDpiForWindow(self.h) / 96
        self.baseline = rect(self.h)
        self.x = (self.baseline[0] + self.baseline[2]) // 2
        self.old_cursor = self.last = cursor()
        self.clicks = []
        self.root = tk.Tk()
        self.root.title("Samewave Rust synthetic witness")
        self.root.overrideredirect(True)
        self.root.attributes("-topmost", True)
        w, h = round(540*self.s), round(256*self.s)
        self.root.geometry(f"{w}x{h}+{self.x-w//2}+0")
        self.root.configure(bg="#dbe5e8")
        self.root.bind("<ButtonRelease-1>", lambda e: self.clicks.append([e.x_root, e.y_root]))

    def __enter__(self):
        return self

    def __exit__(self, *_):
        self.root.destroy()
        if cursor() == self.last:
            USER.SetCursorPos(*self.old_cursor)

    def settle(self, ms=900):
        end = time.monotonic() + ms/1000
        while time.monotonic() < end:
            self.root.update()
            time.sleep(.01)

    def check_foreground(self, reason):
        foreground = USER.GetForegroundWindow()
        if foreground != self.plate:
            self.run.report["focusFailure"] = dict(
                reason=reason, island=foreground == self.h,
                owner=next((k for k, (proc, _) in self.run.live.items()
                            if foreground and owner(foreground) == proc.pid),
                           "other" if foreground else "none"))
            raise AssertionError(reason)

    def top(self, delay=100):
        # Re-establish the two owned layers in order. A different topmost
        # window may have been raised after the plate was created.
        require(owner(self.plate) == os.getpid() and owner(self.h) == self.run.verify("island").pid,
                "Witness ownership changed")
        USER.SetWindowPos(self.plate, W.HWND(-1), 0, 0, 0, 0, 0x13)
        USER.SetWindowPos(self.h, W.HWND(-1), 0, 0, 0, 0, 0x13)
        self.settle(delay)

    def pointer(self, dx, dy, target, click=False, *, lead_ms=65, tail_ms=125):
        x, y = self.x + round(dx*self.s), round(dy*self.s)
        require(cursor() == self.last, "Pointer moved by user; input cancelled")
        actual = hit(x, y)
        if actual != target:
            label = {self.h:"island", self.plate:"witness"}
            self.run.report["unexpectedHit"] = dict(
                expected=label[target], actual=label.get(actual, "not owned"),
                scene=self.run.qa("Scene"), settled=self.run.qa("Settled"),
                visible=bool(USER.IsWindowVisible(self.h)))
            raise AssertionError(f"Expected owned target at ({dx},{dy})")
        require(USER.SetCursorPos(x, y), "Cannot move pointer")
        self.last = (x, y)
        self.settle(lead_ms)
        if not click:
            return
        require(cursor() == self.last and hit(x, y) == target, "Mouse left owned point")
        require(not any(USER.GetAsyncKeyState(k) < 0 for k in (1, 2, 4, 16, 17, 18, 91, 92)),
                "Input already active")
        inputs = (Input*2)(Input(0, Payload(mouse=Mouse(flags=2))),
                           Input(0, Payload(mouse=Mouse(flags=4))))
        at = time.monotonic()
        require(USER.SendInput(2, inputs, C.sizeof(Input)) == 2, "Mouse input failed")
        self.settle(tail_ms)
        return at

    def key(self, vk):
        require(vk in (9, 32), "Only Tab and Space are used")
        require(cursor() == self.last and USER.GetForegroundWindow() == self.h
                and owner(self.h) == self.run.verify("island").pid, "Keyboard target changed")
        require(not any(USER.GetAsyncKeyState(k) < 0 for k in (1, 2, 4, 9, 16, 17, 18, 32, 91, 92)),
                "Input already active")
        inputs = (Input*2)(Input(1, Payload(keyboard=Keyboard(vk=vk))),
                           Input(1, Payload(keyboard=Keyboard(vk=vk, flags=2))))
        require(USER.SendInput(2, inputs, C.sizeof(Input)) == 2, "Keyboard input failed")
        self.settle(80)

    def capture(self, name=None):
        require(rect(self.h) == self.baseline and self.run.qa("Lab") == 1, "Canvas changed or lab active")
        half, height = round(244*self.s), round(215*self.s)
        if self.run.owned_hwnd:
            return self.capture_owned(half, height, name)
        # A different topmost window could cover a corner of the test plate.
        # Never retain a screen sample when a foreign surface overlaps it.
        covered = []
        @ENUM
        def above_plate(hwnd, _):
            if hwnd == self.plate:
                return False
            if USER.IsWindowVisible(hwnd) and owner(hwnd) not in (os.getpid(), owner(self.h)):
                r = W.RECT()
                if USER.GetWindowRect(hwnd, C.byref(r)) and r.left < self.x + half and r.right > self.x - half and r.top < height and r.bottom > 0:
                    covered.append(True)
            return True
        def unobscured():
            covered.clear()
            USER.EnumWindows(above_plate, 0)
            return not covered
        if not unobscured():
            self.top()
            wait("Foreign window overlaps owned screen crop", unobscured, 2)
        for x in (self.x - half, self.x + half):
            for y in (2, height-1):
                require(hit(x, y) == self.plate, "Synthetic backing plate covered")
        require(hit(self.x, round(5*self.s)) == self.h, "Island center obscured")
        image = ImageGrab.grab((self.x - half, 0, self.x + half, height),
                               include_layered_windows=True, all_screens=True)
        require(max(image.getpixel((half, round(4*self.s)))[:3]) < 60, "Unpainted island center")
        if name:
            image.save(self.run.out / (name+".png"))
        return image

    def capture_owned(self, half, height, name):
        # Never read screen pixels on a covered desktop. PW_RENDERFULLCONTENT
        # returns RGB on opaque black. Trace the input region separately.
        h = self.h
        require(owner(h) == self.run.verify("island").pid, "Unexpected PrintWindow target")
        left, top, right, bottom = self.baseline
        w, size = right-left, bottom-top
        require(0 < w <= 8192 and 0 < size <= 8192, "Invalid native canvas")
        header = (W.LONG*10)(40, w, -size, (32 << 16) | 1, 0, 0, 0, 0, 0, 0)
        dc = GDI.CreateCompatibleDC(None)
        require(dc, "No private display context")
        bitmap = old = region = None
        try:
            region = GDI.CreateRectRgn(0, 0, 0, 0)
            require(region, "No empty GDI region")
            # A racing SetWindowRgn can invalidate a cross-process read.
            # Record every missed sample; require a nonempty region to recover.
            def sample():
                require(owner(h) == self.run.live["island"][0].pid, "Lost the island")
                result = USER.GetWindowRgn(h, region)
                if result <= 1:
                    self.run.report.setdefault("missedRegionSamples", []).append(
                        dict(result=result, when=time.time(), frame=name))
                return result > 1
            wait("No island region", sample, .4)
            y = round(5*self.s)
            span = sum(bool(GDI.PtInRegion(region, x, y)) for x in range(w))
            require(span > 0, "Empty region sample")
            bits = C.c_void_p()
            bitmap = GDI.CreateDIBSection(dc, C.byref(header), 0, C.byref(bits), None, 0)
            require(bitmap and bits.value, "No capture DIB")
            old = GDI.SelectObject(dc, bitmap)
            require(old, "Cannot select capture DIB")
            C.memset(bits, 0, w*size*4)
            require(USER.PrintWindow(h, dc, 2), "Owned PrintWindow failed")
            GDI.GdiFlush()
            rgb = Image.frombytes("RGB", (w, size), C.string_at(bits, w*size*4), "raw", "BGRX")
            image = rgb.crop((w//2-half, 0, w//2+half, height))
            image.info["ownedWidth"] = span
        finally:
            if old:
                GDI.SelectObject(dc, old)
            if bitmap:
                GDI.DeleteObject(bitmap)
            if region:
                GDI.DeleteObject(region)
            GDI.DeleteDC(dc)
        if name:
            image.save(self.run.out / (name+".png"))
        return image

    def trace(self, mode):
        run = self.run
        run.send("preferences", settings={"reduced": mode == "reduced"})
        run.await_qa("Motion", 2 if mode == "reduced" else 1)
        samples = []
        run.send("view", mode="timer")
        start = time.monotonic()
        while time.monotonic() - start < .9 or len(samples) < 3:
            self.root.update()
            frame = self.capture()
            samples.append([round((time.monotonic()-start)*1000, 2), self.span(frame)])
            if len(samples) in (1, 3, 6):
                frame.save(run.out / f"{mode}-{len(samples)}.png")
            time.sleep(.008)
        run.await_qa("Scene", 4)
        rich = self.capture(mode+"-rich")
        metric = "SamplesMsAndRegionWidthPx" if run.owned_hwnd else "SamplesMsAndDarkWidthPx"
        run.report[mode+metric] = samples
        require(360*self.s < samples[-1][1] < 400*self.s, "Rich surface not painted")
        if run.owned_hwnd:
            require(rich.convert("L").getextrema()[1] > 200, "PrintWindow returned blank content")
        if mode == "full":
            require(len(set(width for _, width in samples)) >= 3, "No visible intermediate widths")
        run.send("view", mode="compact")
        run.await_qa("Scene", 1)
        self.settle()
        witness = "HRGN" if run.owned_hwnd else "screen"
        run.passed(mode+f" transition, finite {witness} samples and stable HWND", samples=len(samples),
                   applicationReduced=mode == "reduced", effectiveModeCode=run.qa("Motion"))

    def span(self, frame):
        if self.run.owned_hwnd:
            return frame.info["ownedWidth"]
        y = round(5*self.s)
        row = frame.crop((0, y, frame.width, y+1)).convert("L")
        return sum(row.histogram()[:60])

    def open_report(self, variant):
        run = self.run
        run.send("scenario", scenario="S04", labVariant=variant)
        run.send("view", mode="open", scenario="S04")
        start = time.monotonic()
        run.await_qa("Lab", 3)
        run.await_qa("Report", 3)
        run.await_qa("Settled", 1)
        require(run.qa("Lab") == 3, "Summary no longer active")
        ready = round((time.monotonic()-start)*1000)
        run.report.setdefault("summaryReadyMs", {})[variant] = ready
        self.pointer(124, 168, self.h, click=True)
        run.await_qa("Lab", 4)
        run.await_qa("Settled", 1)
        require(run.qa("Lab") == 4 and run.qa("Report") == 3, "Reader no longer active")

    def compare_idle(self, dark):
        # The earlier native delivery used the same #001009 backing plate.
        if self.run.owned_hwnd:
            self.run.report["idlePixelComparison"] = {"status":"NOT_RUN", "reason":"No desktop capture"}
            return
        # Compare every RGB pixel of its original 260x70 capture, unscaled.
        reference = ROOT / "evidence/app-split-20261013/native-delivery/native-s0-screen.png"
        if self.s != 1 or not reference.is_file():
            self.run.report["idlePixelComparison"] = {"status":"NOT_RUN"}
            return
        with Image.open(reference) as original:
            before = original.convert("RGB")
        require(before.size == (260, 70), "Historical S0 dimensions changed")
        left = (dark.width - before.width)//2
        after = dark.crop((left, 0, left + before.width, before.height)).convert("RGB")
        diff = ImageChops.difference(before, after)
        exact = sum(diff.getpixel((x, y)) == (0, 0, 0)
                    for x in range(diff.width) for y in range(diff.height))
        size = diff.width * diff.height
        self.run.report["idlePixelComparison"] = dict(
            status="EXACT" if exact == size else "DIFFERENT",
            reference=reference.relative_to(ROOT).as_posix(), sha256=sha(reference),
            candidate="dark-idle.png", candidateLeft=left, totalPixels=size,
            changedPixels=size-exact, changedBounds=diff.getbbox(),
            maxAbsChannelDelta=max(v for _, v in diff.getextrema()),
            meanAbsChannelDelta=sum(i*n for channel in diff.split()
                                    for i,n in enumerate(channel.histogram()))/(size*3))

    def controls(self, name):
        # Sample the symbols themselves, not just the black silhouette. The
        # earlier browser regression left all three outside these regions.
        frame = self.capture(name)
        def bright(left, top, right, bottom):
            x = frame.width // 2
            roi = frame.crop((x + round(left*self.s), round(top*self.s),
                              x + round(right*self.s), round(bottom*self.s)))
            return sum(roi.convert("L").histogram()[101:])
        return dict(header=bright(-170, 12, -140, 42), close=bright(146, 18, 162, 38),
                    play=bright(76, 116, 100, 140))

    def reverse(self):
        run, h = self.run, self.h
        reference = ROOT / "evidence/rust-island-pixel-20261213/reverse/real2.json"
        info = dict(mouseIntervalsMs=[], reentryCodes={}, samples={})
        if reference.is_file():
            original = next(case for case in json.loads(reference.read_text(encoding="utf-8"))["cases"]
                            if case["name"] == "real2-reverse")
            clicks = original["clicks"]
            info["original"] = dict(reference=str(reference.relative_to(ROOT)),
                                    sha256=sha(reference), startHit=clicks[-1],
                                    timerAfterClick=original["samples"][-1]["timer"],
                                    offsetDip=original["samples"][-1]["offset"],
                                    mouseIntervalsMs=[round(b["now"]-a["now"], 2)
                                                      for a,b in zip(clicks, clicks[1:3])])
        run.report["reentry"] = info
        samples = info["samples"]

        def ready():
            run.await_qa("Settled", 1)
            require(run.qa("Scene") == 4 and run.qa("Timer") == 1 and run.qa("Motion") == 1,
                    "Expected stable full-motion timer panel")
            self.settle(100)

        def restore_idle():
            self.pointer(144, 128, h, click=True)
            run.await_qa("Timer", 1)
            self.pointer(234, 105, self.plate, click=True)
            run.await_qa("Scene", 1)
            run.await_qa("Settled", 1)
            self.check_foreground("Synthetic witness lost foreground")
            self.top()

        # Match the three positions in the original real-time repro. Require
        # the actual interruption signal so a slow, ordinary re-open fails.
        self.top()
        run.await_qa("Reentry", 1)
        first = self.pointer(0, 8, h, click=True, tail_ms=0)
        run.await_qa("Scene", 4)
        self.settle(max(0, 215-(time.monotonic()-first)*1000))
        require(run.qa("Settled") == 2, "Missed the rich entrance")
        clicks = len(self.clicks)
        second = self.pointer(234, 105, self.plate, click=True, lead_ms=24, tail_ms=60)
        # Clicking a topmost plate can itself raise the witness above the island.
        self.top(30)
        require(len(self.clicks) == clicks + 1, "Outside release missed the plate")
        third = self.pointer(0, 8, h, click=True, lead_ms=15)
        info["mouseIntervalsMs"] = [round((second-first)*1000, 2), round((third-second)*1000, 2)]
        run.await_qa("Reentry", 3)
        ready()
        info["reentryCodes"]["mouse"] = run.qa("Reentry")
        samples["mouse"] = self.controls("reverse-click")
        require(all(samples["mouse"].values()), "Re-opened panel still clipped")
        # Same relative position as (470, 128) in the 768-wide browser sample.
        self.pointer(86, 128, h, click=True)
        run.await_qa("Timer", 2)
        self.pointer(86, 128, h, click=True)
        run.await_qa("Timer", 3)
        info["timerAfterClicks"] = "running then paused"
        restore_idle()

        for mode in ("hover", "keyboard"):
            run.send("view", mode="timer")
            run.await_qa("Scene", 4)
            require(run.qa("Settled") == 2, "Missed the programmatic rich entrance")
            run.send("view", mode="compact")
            self.settle(70)
            run.send("view", mode="timer")
            run.await_qa("Reentry", 2)
            ready()
            info["reentryCodes"][mode+"Before"] = run.qa("Reentry")
            self.check_foreground("Programmatic re-entry took focus")
            before = self.controls("reverse-" + mode + "-before")
            samples[mode+"Before"] = before
            require(not any(before.values()), "Expected the original unengaged offset")
            if mode == "hover":
                self.pointer(86, 128, h)
                self.check_foreground("Hover took keyboard focus")
            else:
                require(cursor() == self.last and hit(*self.last) == self.plate,
                        "Pointer must stay outside during keyboard engagement")
                USER.SetForegroundWindow(h)
                wait("native focus", lambda: USER.GetForegroundWindow() == h)
            run.await_qa("Reentry", 3)
            ready()
            info["reentryCodes"][mode] = run.qa("Reentry")
            samples[mode] = self.controls("reverse-" + mode + "-after")
            require(all(samples[mode].values()), f"{mode} recovery left clipped controls")
            if mode == "hover":
                self.pointer(86, 128, h, click=True)
            else:
                # Traverse Close, activity tray and Start using actual input.
                for vk in (9, 9, 9, 32):
                    self.key(vk)
            run.await_qa("Timer", 2)
            info[mode+"Started"] = True
            restore_idle()
        run.passed("rapid reverse, pointer and keyboard recenter controls and operate timer")

    def exercise(self):
        run, h = self.run, self.h
        self.root.update()
        self.plate = USER.GetAncestor(self.root.winfo_id(), 2)
        require(owner(self.plate) == os.getpid(), "Not our witness")
        USER.SetForegroundWindow(self.plate)
        self.top()
        style = USER.GetWindowLongW(h, -16) & 0xffffffff
        exstyle = USER.GetWindowLongW(h, -20) & 0xffffffff
        hardware = run.qa("Renderer") == 1
        expected = {1: 0x08200088, 2: 0x08080088, 3: 0x08280088}[run.qa("Renderer")]
        require(not style & 0x00c40000 and exstyle & 0x08280088 == expected, "Unexpected native chrome")
        require(self.baseline[1] == 0 and abs(self.x - USER.GetSystemMetrics(0)/2) <= 1,
                "Expected top-center notch")
        run.passed("native geometry and chrome", dpi=round(96*self.s), hwnd=h,
                   rect=self.baseline, style=hex(style), exstyle=hex(exstyle))
        self.pointer(130, 70, self.plate, click=True)
        require(len(self.clicks) == 1, "Transparent hit did not reach backing plate")
        self.top()
        self.settle(2300)
        before = self.capture("light-idle")
        self.pointer(0, 12, h)
        self.settle(350)
        after = self.capture("light-hover")
        changed = ImageChops.difference(before, after).getbbox()
        require(changed is None, f"Idle hover changed pixels {changed}")
        half = before.width//2
        dark = before.crop((half-round(55*self.s), round(4*self.s),
                            half+round(55*self.s), round(24*self.s)))
        require(dark.getbbox() is None, "Idle center is not pure black")
        self.root.configure(bg="#001009")
        self.settle(2300)  # include the bounded 2 s background luminance sample
        dark = self.capture("dark-idle")
        require(max(dark.convert("L").getextrema()) <= 150, "Bright edge on dark plate")
        self.compare_idle(dark)
        self.root.configure(bg="#dbe5e8")
        self.pointer(0, 12, h, click=True)
        run.await_qa("Scene", 4)
        self.settle()
        self.capture("click-rich")
        if run.renderer == "device-loss":
            run.await_qa("Renderer", 3)
            require(run.qa("GpuFailure") == 0x887A0005, "Expected simulated DXGI device removal")
            require(run.qa("GpuFrames") > 0, "No GPU frames before simulated loss")
            require(USER.GetWindowLongW(h, -20) & 0x08280088 == 0x08280088,
                    "The HWND did not return to layered presentation")
            run.passed("same HWND and full painting after simulated device removal", hwnd=h)
        elif hardware:
            require(run.qa("Renderer") == 1 and run.qa("FilterFrames") > 0,
                    "No hardware filter pass during expansion")
            run.passed("D3D11 Present and panel filtering", frames=run.qa("GpuFrames"),
                       filtered=run.qa("FilterFrames"), gpuiBodies=run.qa("GpuiFrames"))
        self.pointer(234, 105, self.plate, click=True)
        require(len(self.clicks) == 2, "Expanded transparent side did not pass input")
        run.await_qa("Scene", 1)
        self.top()
        self.settle()
        run.passed("owned HWND hover RGB, real click-through" if run.owned_hwnd else
                   "light/dark plates, identical empty hover, real click-through", clicks=list(self.clicks))
        self.trace("full")
        self.reverse()
        self.trace("reduced")
        run.send("preferences", settings={"reduced": False})
        run.await_qa("Motion", 1)
        run.send("personal", command="start", duration=300000)
        run.await_qa("Timer", 2)
        run.send("personal", command="pause")
        run.await_qa("Timer", 3)
        run.send("personal", command="resume")
        deadline = run.deadline()
        run.send("view", mode="compact")
        run.await_qa("Scene", 2)
        self.settle()
        resting = self.span(self.capture("timer-compact"))
        self.pointer(0, 12, h)
        self.settle()
        peek = self.span(self.capture("timer-peek"))
        self.pointer(234, 105, self.plate)
        self.settle()
        returned = self.span(self.capture())
        require(peek > resting + 8*self.s and abs(returned-resting) <= 2, "Unexpected Compact Peek")
        run.passed("Compact Peek returns to prior width", widths=[resting, peek, returned])
        if any(client["role"] == "preview" for client in run.request()["clients"]):
            run.send("personal", command="end", targetClientId="preview")
            run.send("preferences", settings={"reduced": True})
            run.await_qa("Motion", 2)
            require(run.deadline() == deadline, "Preview changed desktop timer")
            run.send("preferences", settings={"reduced": False})
            run.await_qa("Motion", 1)
            run.passed("preview-targeted end accepted, desktop deadline unchanged")
        else:
            run.report["previewIsolation"] = "NOT_RUN, no preview client"
        USER.SetForegroundWindow(self.plate)
        self.top()
        for scenario, scene in [("S03", 4), ("S04", 3)]:
            require(USER.GetForegroundWindow() == self.plate, "Synthetic witness missing foreground")
            run.send("scenario", scenario=scenario, stage=0)
            run.await_qa("Scene", scene)
            self.settle()
            self.capture(scenario)
            require(USER.GetForegroundWindow() == self.plate, "Notification took keyboard focus")
            require(run.deadline() == deadline, "Notification changed timer")
            run.passed("notification preserves focus and timer", scenario=scenario, foreground=self.plate)
            run.send("view", mode="compact")
            run.await_qa("Scene", 2)
            self.settle()
        self.capture("satellite")
        self.pointer(170, 18, h, click=True)
        run.await_qa("Scene", 4)
        self.settle()
        self.capture("satellite-rich")
        self.pointer(234, 105, self.plate)
        run.send("view", mode="compact")
        self.settle(130)
        run.send("view", mode="timer")
        self.settle(110)
        run.send("view", mode="compact")
        run.await_qa("Scene", 2)
        self.settle()
        require(rect(h) == self.baseline and run.deadline() == deadline, "Retarget changed HWND or timer")
        run.passed("Minimal click and rapid Compact/Rich/Compact preserve HWND and deadline")
        run.send("reset")
        # Neither the report nor its owned window is captured.
        self.open_report("extended")
        work = W.RECT()
        require(USER.SystemParametersInfoW(48, 0, C.byref(work), 0), "No available work area")
        height = min(580, max(380, work.bottom/self.s-100), max(120, work.bottom/self.s-16))
        self.pointer(-132, height-32, h, click=True)
        source = wait("source reader", lambda: USER.FindWindowW("Samewave.Native.SourceReader", None))
        require(owner(source) == owner(h), "Reader not owned by native island")
        wait("visible source reader", lambda: owner(source) == owner(h) and USER.IsWindowVisible(source))
        run.send("configure", settings={"privacy": True})
        run.await_qa("Lab", 1)
        run.await_qa("Report", 1)
        wait("source reader release", lambda: not USER.FindWindowW("Samewave.Native.SourceReader", None))
        run.send("reset")
        require(run.deadline() == deadline, "Source reset changed timer")
        run.passed("lab and native source reader closed on privacy change, deadline preserved")
        self.open_report("normal")
        self.pointer(132, height-32, h, click=True, tail_ms=0)
        run.await_qa("Lab", 5, interval=.002)
        require(run.qa("Report") == 1, "Report retained during the clearing handoff")
        run.await_qa("Lab", 6)
        run.await_qa("Report", 1)
        run.await_qa("Lab", 1)
        require(run.deadline() == deadline, "Lab completion changed timer")
        run.passed("read, immediate clear, done and return stages, deadline unchanged")
        expected = expected_backend(run.renderer, after_interaction=True)
        require(run.qa("Renderer") == expected, "Renderer changed unexpectedly")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--output", required=True, type=Path)
    parser.add_argument("--port", type=int, default=17323, choices=range(17323, 17333))
    parser.add_argument("--owned-hwnd", action="store_true",
                        help="Use only the owned PrintWindow RGB + HRGN, mark desktop pixels NOT_RUN")
    parser.add_argument("--renderer", choices=["default", "auto", "cpu", "gpu", "no-device", "device-loss"],
                        help="Verify the requested backend, or inject one QA-only fault")
    parser.add_argument("--liquid", action="store_true", help="Exercise optional liquid connections and rim")
    args = parser.parse_args()
    out = (ROOT / args.output).resolve()
    require((ROOT/"evidence").resolve() in out.parents and not out.exists(), "Use a fresh evidence directory")
    require(not applications() and not listeners(args.port)
            and not USER.FindWindowW("Samewave.NativeIsland", None), "Existing app or port, nothing touched")
    require(desktop_ready(), "Need an unlocked interactive desktop for native QA")
    foreground = USER.GetForegroundWindow()
    renderer = args.renderer or "default"
    require(not args.owned_hwnd or renderer in ("default", "cpu", "no-device"),
            "PrintWindow cannot verify a DirectComposition surface. Use the screen plate.")
    run = Run(out, args.port, args.owned_hwnd, renderer, args.liquid)
    run.save()
    try:
        run.lifecycle()
        run.report["status"] = "PASS"
    except Exception as exc:
        run.report["failure"] = str(exc)
        raise
    finally:
        owned = {p.pid for p, _ in run.live.values()} | {os.getpid()}
        restore = owner(USER.GetForegroundWindow()) in owned
        try:
            run.cleanup()
        finally:
            if restore and foreground:
                USER.SetForegroundWindow(foreground)
            if run.report.get("cleanupIssues") or run.report.get("remainingApps", True) or run.report.get("remainingListeners", True):
                run.report["status"] = "CLEANUP_FAILURE"
            run.save()
    require(run.report["status"] == "PASS", "Review QA cleanup")


if __name__ == "__main__":
    main()
