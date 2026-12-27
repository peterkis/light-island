"""Ownership checks and finite input for the two Samewave tools on Windows."""
from __future__ import annotations

import ctypes as C
from ctypes import wintypes as W
import json
import os
from pathlib import Path
import runpy
import sys
import time
import tkinter as tk

from PIL import ImageGrab
import psutil

ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT/"scripts"))
performance = runpy.run_path(str(ROOT/"scripts/compare-island-performance.py"))
native = performance["qa"]
USER, Run, Input, Payload, Keyboard, Mouse, applications, owner, cursor, hit, rect, require, sha, listeners = (
    native[n] for n in ("USER", "Run", "Input", "Payload", "Keyboard", "Mouse", "applications",
                         "owner", "cursor", "hit", "rect", "require", "sha", "listeners"))
clock = time.perf_counter
USER.GetAsyncKeyState.restype = C.c_short
USER.IsWindow.argtypes = [W.HWND]
USER.GetClientRect.argtypes = [W.HWND, C.POINTER(W.RECT)]
USER.ClientToScreen.argtypes = [W.HWND, C.POINTER(W.POINT)]
USER.GetWindowDisplayAffinity.argtypes = [W.HWND, C.POINTER(W.DWORD)]
USER.GetDlgItem.argtypes = [W.HWND, C.c_int]
USER.GetDlgItem.restype = W.HWND
USER.RegisterHotKey.argtypes = [W.HWND, C.c_int, W.UINT, W.UINT]
USER.UnregisterHotKey.argtypes = [W.HWND, C.c_int]
USER.SendMessageW.argtypes = [W.HWND, W.UINT, W.WPARAM, W.LPARAM]
USER.SendMessageW.restype = W.LPARAM
USER.GetMenuItemID.argtypes = [W.HMENU, C.c_int]
USER.GetMenuItemRect.argtypes = [W.HWND, W.HMENU, W.UINT, C.POINTER(W.RECT)]
KERNEL = C.windll.kernel32
KERNEL.GetTickCount.restype = W.DWORD
KERNEL.GetTickCount64.restype = C.c_uint64
ASK, REPORTS = 1, 2
TOOLS = {ASK: ord("Q"), REPORTS: ord("L")}
KINDS = {ASK: "ask", REPORTS: "reports"}
HOST = ROOT/"dist/desktop/samewave-business.exe"
ISLAND = ROOT/"dist/desktop/samewave-island.exe"


def idle_seconds():
    info = (W.DWORD*2)(8, 0)
    require(USER.GetLastInputInfo(C.byref(info)), "No interactive desktop")
    return ((KERNEL.GetTickCount()-info[1]) & 0xffffffff)/1000


def diag(window, key):
    return USER.GetPropW(window, "Samewave.Tool."+key) or 0


def keyboard(vk, flags=0, scan=0):
    return Input(1, Payload(keyboard=Keyboard(vk=vk, flags=flags, scan=scan)))


def chord(*keys):
    return [keyboard(k) for k in keys] + [keyboard(k, 2) for k in reversed(keys)]


def unicode_keys(value):
    # The fixed synthetic probes use only BMP characters. No clipboard.
    return [keyboard(0, flags, ord(ch)) for ch in value for flags in (4, 6)]


def bounds(hwnd):
    r, p = W.RECT(), W.POINT()
    require(USER.GetClientRect(hwnd, C.byref(r)) and USER.ClientToScreen(hwnd, C.byref(p)),
            "Client no longer exists")
    return p.x, p.y, p.x+r.right, p.y+r.bottom


def owned_child(child, record, parent):
    return (child.is_running() and child.create_time() == record["created"] and
            child.ppid() == parent.pid and Path(child.exe()) == HOST and
            record["pid"] == child.pid)


class Probe(Run):
    """All waits are bounded. SendInput is restricted to the witness and verified descendants."""

    def __init__(self, out, port, args):
        super().__init__(out, port, renderer="default")
        self.host_sha = args.business_sha.lower()
        self.island_sha = args.island_sha.lower()
        self.report.update(probeSHA256=sha(Path(__file__)), suite=args.suite,
                           capture="Owned, foreground, local sample clients only", businessSHA256=self.host_sha,
                           helpers=[], latency=[], resources={}, initialIdleSeconds=idle_seconds())
        self.children = {}
        self.original = USER.GetForegroundWindow()
        self.root = None
        self.old_cursor = self.last = cursor()
        self.plate = 0
        self.start_time = clock()
        self.save()

    def setup(self):
        require(not applications() and not listeners(self.port), "Existing app or port, nothing touched")
        require(sha(ISLAND) == self.island_sha and sha(HOST) == self.host_sha, "Unverified executable")
        # Wait on the same quiet-desktop condition as the island benchmark,
        # with no application, witness, keyboard or mouse activity while waiting.
        entered = clock()
        while idle_seconds()<60 or not native["desktop_ready"]():
            require(clock()-entered<1200 and not (self.out/"STOP").exists(),"Desktop stayed busy or operator stopped QA")
            time.sleep(1)
        require(not applications() and not listeners(self.port),"App or port already in use")
        self.report["quietWaitSeconds"]=round(clock()-entered,2)
        self.old_cursor = self.last = cursor()
        self.original=USER.GetForegroundWindow()
        self.root = tk.Tk()
        self.root.title("Samewave synthetic input witness")
        self.root.geometry("270x58+22+84")
        tk.Label(self.root, text="同频 · 合成桌面测试", pady=10).pack()
        self.root.update()
        self.plate = USER.GetAncestor(self.root.winfo_id(), 2)
        require(self.plate and owner(self.plate) == os.getpid(), "Missing owned witness")
        self.focus_witness()
        self.report["status"] = "RED"

    def focus_witness(self, *, after_workbench=False):
        # A newly launched workbench can take foreground before the first
        # shortcut. This setup step must finish before testing notifications.
        def owned_desktop():
            require(native["desktop_ready"]() and owner(self.plate)==os.getpid()
                    and cursor()==self.last, "Desktop or witness changed")
            if after_workbench:
                active=USER.GetForegroundWindow()
                require(active==self.plate or owner(active)==self.verify("workbench").pid,
                        "Unexpected foreground after workbench launch")
        owned_desktop()
        USER.SetForegroundWindow(self.plate)
        self.settle(.15)
        if USER.GetForegroundWindow()!=self.plate:
            # Windows may keep a freshly created, inactive witness in the
            # background. Click only its own verified client after raising
            # that client. No keystrokes are sent to a foreign foreground.
            if after_workbench:
                # The first witness click can have reset the idle clock.
                self.await_("quiet workbench desktop",lambda:idle_seconds()>=60,65,interval=.1)
            owned_desktop()
            require(idle_seconds()>=59.9, "Desktop no longer idle")
            USER.SetWindowPos(self.plate,W.HWND(-1),0,0,0,0,0x13)
            try:
                self.settle(.12)
                x,y,right,bottom=bounds(self.plate)
                target=((x+right)//2,(y+bottom)//2)
                require(hit(*target)==self.plate and owner(self.plate)==os.getpid() and cursor()==self.last,
                        "Cannot establish an owned input target")
                require(USER.SetCursorPos(*target), "Cannot place pointer on owned witness")
                self.last=target
                self.settle(.12)
                owned_desktop()
                require(cursor()==target and hit(*target)==self.plate and owner(self.plate)==os.getpid()
                        and not any(USER.GetAsyncKeyState(k)<0 for k in (1,2,4,16,17,18)),
                        "Focus click no longer targets the owned client")
                batch=(Input*2)(*[Input(0,Payload(mouse=Mouse(flags=f))) for f in (2,4)])
                require(USER.SendInput(2,batch,C.sizeof(Input))==2,"Witness click failed")
                self.report.setdefault("witnessClicks",[]).append("workbench" if after_workbench else "setup")
                self.settle(.12)
            finally:
                if owner(self.plate)==os.getpid():
                    USER.SetWindowPos(self.plate,W.HWND(-2),0,0,0,0,0x13)
        self.await_("witness foreground", lambda: USER.GetForegroundWindow() == self.plate)

    def await_(self, name, probe, timeout=6., interval=.006):
        end = clock()+timeout
        while clock() < end:
            if self.root:
                self.root.update()
            value = probe()
            if value:
                return value
            time.sleep(interval)
        raise TimeoutError(name)

    def settle(self, seconds=.13):
        end = clock()+seconds
        while clock() < end:
            self.root.update()
            time.sleep(.005)

    def launch(self, *flags, mask=7, motion="full"):
        require(not applications(), "Existing application, no new instance")
        self.start("island", motion, business_flags=flags)
        require(self.live["island"][1]["sha256"] == self.island_sha, "Island changed during run")
        require(self.qa("Hotkeys") == mask, f"Unexpected hotkey mask {self.qa('Hotkeys')}, expected {mask}")
        require(not self.qa("BusinessPid") and not self.qa("BusinessStarts"), "Business was loaded eagerly")
        require(not self.qa("GpuFrames") and not self.qa("GpuFailure"), "Unexpected island GPU path")
        self.passed("CPU island alone", hwnd=self.h, renderer=self.qa("Renderer"), hotkeys=mask, flags=flags)

    def helper(self):
        parent = self.verify("island")
        pid = self.qa("BusinessPid")
        require(pid > 0, "Missing helper")
        if pid not in self.children:
            child = psutil.Process(pid)
            record = {"pid": pid, "created": child.create_time(), "parent": child.ppid(),
                      "sha256": sha(HOST), "exe": str(HOST)}
            require(owned_child(child, record, parent) and record["sha256"] == self.host_sha and
                    record["created"] >= parent.create_time(), "Unverified business host")
            self.children[pid] = child, record
            self.report["helpers"].append(record)
        child, record = self.children[pid]
        require(owned_child(child, record, parent), "Business host changed")
        return child

    def check_tool(self, hwnd, tool=None):
        child = self.helper()
        require(owner(hwnd) == child.pid and diag(hwnd, "Kind") in TOOLS and
                (not tool or diag(hwnd, "Kind") == tool), "Window ownership changed")
        return child

    def foreground(self, expected):
        require(native["desktop_ready"]() and USER.GetForegroundWindow() == expected, "Non-interactive or unexpected foreground, input cancelled")
        if expected == self.plate:
            require(owner(expected) == os.getpid(), "Witness lost")
        elif expected == self.h or (expected and expected==USER.FindWindowW("#32768",None)):
            require(owner(expected) == self.verify("island").pid, "Lost island or owned popup")
        else:
            self.check_tool(expected)

    def send_inputs(self, target, events, *, timed=False):
        self.foreground(target)
        require(cursor() == self.last, "Pointer moved by user, input cancelled")
        require(not any(USER.GetAsyncKeyState(k) < 0 for k in (1, 2, 4, 16, 17, 18, 32, 81, 76, 91, 92)),
                "Keyboard already in use")
        batch = (Input*len(events))(*events)
        require(USER.GetForegroundWindow() == target, "Foreground changed before input")
        start = clock()
        require(USER.SendInput(len(events), batch, C.sizeof(Input)) == len(events), "SendInput failed")
        if not timed:
            self.settle(.035)
        return start

    def key(self, window, *keys):
        self.send_inputs(window, chord(*keys))

    def type(self, window, value, count=None):
        self.send_inputs(window, unicode_keys(value))
        self.expect(window, "Input", len(value) if count is None else count)

    def expect(self, hwnd, key, value, timeout=5.):
        self.check_tool(hwnd)
        self.await_(f"{key} == {value}", lambda: owner(hwnd) == self.qa("BusinessPid") and
                    diag(hwnd, key) == value, timeout)
        self.check_tool(hwnd)

    def wait_tool(self, tool, timeout=15.):
        def active():
            hwnd = USER.GetForegroundWindow()
            return hwnd if (hwnd and diag(hwnd, "Kind") == tool and diag(hwnd, "Focus") and
                            USER.IsWindowVisible(hwnd) and owner(hwnd) == self.qa("BusinessPid")) else 0
        hwnd = self.await_(KINDS[tool]+" foreground and ready input", active, timeout, interval=.001)
        return hwnd

    def hotkey(self, *tools):
        mask = self.qa("Hotkeys")
        require(all(mask & (1 << t) for t in tools), "Shortcut not registered")
        target = USER.GetForegroundWindow()
        return self.send_inputs(target, [e for t in tools for e in chord(17, 18, TOOLS[t])], timed=True)

    def show(self, tool, renderer=1):
        self.hotkey(tool)
        hwnd = self.wait_tool(tool)
        self.check_tool(hwnd, tool)
        self.expect(hwnd, "Renderer", renderer)
        self.await_("open ack", lambda: self.qa("BusinessWindows") & tool)
        return hwnd

    def wake_to_input(self, tool, phase, renderer):
        # Keep process enumeration and hashing outside the timed interval.
        # Verify PID from the island's private link, the window's role and
        # focus before committing a single synthetic unicode character.
        payload = (Input*2)(*unicode_keys("岛" if tool == ASK else "血"))
        before = self.qa("BusinessStarts")
        start = self.hotkey(tool)
        h = self.wait_tool(tool)
        focus = clock()
        pid = owner(h)
        require(pid and self.qa("BusinessPid") == pid and cursor() == self.last and
                USER.GetForegroundWindow() == h and not diag(h, "Input"),
                "Unexpected owner, input or previous session")
        require(USER.SendInput(2, payload, C.sizeof(Input)) == 2, "Typed input failed")
        self.await_("first committed character", lambda: diag(h, "Input") == 1, 5., interval=.001)
        end = clock()
        self.check_tool(h, tool)
        self.expect(h, "Renderer", renderer)
        self.await_("activation ack", lambda: self.qa("BusinessWindows") & tool)
        if tool == REPORTS:
            self.expect(h, "Rows", 600)
        starts = self.qa("BusinessStarts")-before
        require(starts == int(phase == "cold"), "Unexpected process restart")
        self.report["latency"].append(dict(tool=KINDS[tool], phase=phase, pid=pid, hwnd=h,
            renderer=renderer, generation=diag(h,"Window"), focusedMs=round((focus-start)*1000,3),
            committedMs=round((end-start)*1000,3)))
        return h

    def menu(self, tool):
        # Use the real modeless popup and its measured item rectangle, not
        # a coordinate guessed from the taskbar, theme, font or screen DPI.
        self.await_("settled idle before opening menu", lambda:self.qa("Scene")==1 and self.qa("Settled")==1)
        x, y, right, _ = rect(self.h)
        center = ((x+right)//2, y+round(15*USER.GetDpiForWindow(self.h)/96))
        require(cursor()==self.last and hit(*center)==self.h, "Island menu target changed")
        require(USER.SetCursorPos(*center), "Could not position cursor over island")
        self.last=center
        self.settle(.1)
        require(hit(*center)==self.h, "Lost island after hover")
        self.send_inputs(USER.GetForegroundWindow(),[Input(0,Payload(mouse=Mouse(flags=f))) for f in (32,64)])
        pid = self.verify("island").pid
        def popup():
            handle=USER.FindWindowW("#32768",None)
            return handle if handle and owner(handle)==pid and USER.IsWindowVisible(handle) else 0
        window=self.await_("owned popup",popup)
        menu=USER.SendMessageW(window,0x01e1,0,0)
        r=W.RECT()
        require(menu and USER.GetMenuItemID(menu,tool)==6+tool and
                USER.GetMenuItemRect(None,menu,tool,C.byref(r)),"Wrong tool command on popup")
        pt=((r.left+r.right)//2,(r.top+r.bottom)//2)
        require(cursor()==self.last and hit(*pt)==window and USER.SetCursorPos(*pt),"Lost popup target")
        self.last=pt
        self.settle(.08)
        require(hit(*pt)==window and owner(window)==pid,"Menu target changed before click")
        self.send_inputs(USER.GetForegroundWindow(),[Input(0,Payload(mouse=Mouse(flags=f))) for f in (2,4)])
        hwnd=self.wait_tool(tool)
        self.check_tool(hwnd,tool)
        return hwnd

    def command(self, tool):
        require(owner(self.h) == self.verify("island").pid, "Wrong menu receiver")
        require(USER.PostMessageW(self.h, 0x111, 6+tool, 0), "Menu command failed")
        return self.wait_tool(tool)

    def close(self, h, *, keyboard_close=False):
        self.check_tool(h)
        kind = diag(h, "Kind")
        if keyboard_close:
            self.key(h, 17, ord("W"))
        else:
            require(USER.PostMessageW(h, 0x10, 0, 0), "Close failed")
        self.gone(h, kind)

    def gone(self, h, kind):
        self.await_("physical window close", lambda: not USER.IsWindow(h))
        self.await_("closed notification", lambda: not self.qa("BusinessWindows") & kind)

    def retired(self, seconds=6.):
        self.await_("helper retired", lambda: not self.qa("BusinessPid") and
                    not self.verify("island").children(recursive=True), seconds, interval=.025)
        require(not self.qa("BusinessWindows") and not self.qa("BusinessPending"), "Reader still alive")
        require(not any(c.is_running() for c,_ in self.children.values()), "Stale host survived")
        self.passed("island alone after retirement", starts=self.qa("BusinessStarts"))

    def position(self, hwnd, dx, dy):
        self.foreground(hwnd)
        x,y,right,bottom = bounds(hwnd)
        scale = USER.GetDpiForWindow(hwnd)/96
        px = (right if dx < 0 else x) + round(dx*scale)
        py = (bottom if dy < 0 else y) + round(dy*scale)
        require(cursor() == self.last and hit(px,py) == hwnd, "Pointer target not owned")
        require(USER.SetCursorPos(px,py), "Pointer move failed")
        self.last = px,py
        self.settle(.05)
        require(hit(*self.last) == hwnd, "Lost pointer target")

    def click(self, hwnd, dx, dy):
        self.position(hwnd,dx,dy)
        self.send_inputs(hwnd,[Input(0,Payload(mouse=Mouse(flags=k))) for k in (2,4)])
        self.settle(.08)

    def wheel(self, hwnd, steps=-1):
        require(hit(*self.last) == hwnd, "Wheel target changed")
        self.send_inputs(hwnd,[Input(0,Payload(mouse=Mouse(flags=0x800, data=steps*120)))],timed=True)

    def picture(self, h, name):
        self.settle(.28)
        self.foreground(h)
        require(self.qa("Online") == 2 and (diag(h,"Kind") == ASK or diag(h,"Source") == 2),
                "No capture for connected data or unexpected content")
        x,y,right,bottom = bounds(h)
        for sy in range(y+2,bottom,25):
            for sx in range(x+2,right,25):
                require(hit(sx,sy) == h, "Unowned overlay, no screenshot taken")
        image = ImageGrab.grab(bbox=(x,y,right,bottom))
        self.foreground(h)
        image.save(self.out / (name+".png"))

    def teardown(self):
        active = USER.GetForegroundWindow()
        restore = (active in (self.h if hasattr(self,"h") else None,self.plate)
                   or owner(active) in self.children)
        if "island" in self.live:
            p = self.verify("island")
            if p.children(recursive=True):
                record=self.live["island"][1]
                require(sha(ISLAND)==self.island_sha and owner(self.h)==p.pid, "Cannot close unowned island")
                require(USER.PostMessageW(self.h, 0x10, 0, 0), "Close island with host failed")
                record.update(exitCode=p.wait(10),shutdown="WM_CLOSE with helper")
                del self.live["island"]
        self.cleanup()
        if self.root:
            self.root.destroy()
        if cursor() == self.last and self.last != self.old_cursor:
            USER.SetCursorPos(*self.old_cursor)
        if restore and self.original:
            USER.SetForegroundWindow(self.original)
        self.report["remainingApps"] = applications()
        self.report["remainingListeners"] = list(listeners(self.port))
        self.report["elapsedSeconds"] = round(clock()-self.start_time,2)
        if self.report.get("cleanupIssues") or self.report["remainingApps"] or self.report["remainingListeners"]:
            self.report["status"]="CLEANUP_FAILURE"
        self.save()
