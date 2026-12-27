# /// script
# requires-python = ">=3.11"
# dependencies = ["pillow>=10", "psutil>=6"]
# ///
"""Test release mode with only the Rust EXE in a separate deployment directory."""
import ctypes as C
from ctypes import wintypes as W
import hashlib, json, os, pathlib, runpy, shutil, subprocess, sys, time
import psutil
from pathlib import Path
qa = runpy.run_path("scripts/qa-native-rust.py")
owner, require, wait, sha, cursor, hit, rect = [qa[x] for x in ("owner", "require", "wait", "sha", "cursor", "hit", "rect")]
USER, Mouse, applications, listeners = [qa[x] for x in ("USER","Mouse","applications","listeners")]
require(len(sys.argv) in (3,4) and sys.argv[1].isdigit() and
        (len(sys.argv)==3 or sys.argv[3]=="--foreground-launcher"),
        "Expected run index and candidate SHA256 [--foreground-launcher]")
out = Path(__file__).resolve().parent/("standalone-"+sys.argv[1])
require(not out.exists(),"Use a new standalone run index")
temp = out/"temp"
port = 17325
require(not applications() and not listeners(port) and not USER.FindWindowW("Samewave.NativeIsland", None),
        "Active application or fixture port occupied")
src = Path("dist/desktop/samewave-island.exe").resolve()
dest = temp/"single"/src.name
require(sha(src)==sys.argv[2].lower(), "Wrong candidate")
dest.parent.mkdir(parents=True)
shutil.copyfile(src, dest)
require(sha(src) == sha(dest), "Copied exe hash mismatch")
env = dict(os.environ, TEMP=str(temp), TMP=str(temp), APPDATA=str(temp/"roaming"), LOCALAPPDATA=str(temp/"local"),
           ISLAND_DEMO_PORT=str(port), ISLAND_DEMO_URL=f"ws://127.0.0.1:{port}/events")
(temp/"roaming").mkdir()
(temp/"local").mkdir()
startup = subprocess.STARTUPINFO()
startup.dwFlags=subprocess.STARTF_USESHOWWINDOW
startup.wShowWindow=subprocess.SW_HIDE
report = dict(status="SETUP_FAILURE", deployment=str(dest.parent), appSHA256=sha(dest),
              files=[f.name for f in dest.parent.iterdir()], arguments=[], sourcePort=port,
              started=time.strftime("%Y-%m-%dT%H:%M:%S%z"), probeSHA256=sha(Path(__file__)))
require(report["files"] == [dest.name], "Only the new EXE should be present")
def launch():
    return psutil.Popen([str(dest)], env=env, cwd=dest.parent, startupinfo=startup)
def verify(process):
    return (process.is_running() and process.ppid()==os.getpid()
            and Path(process.exe())==dest and process.create_time()==report["created"]
            and sha(dest)==report["appSHA256"])
Input, Keyboard, Payload = (qa[k] for k in ("Input","Keyboard","Payload"))
def key(vk, flags=0):
    return Input(kind=1,data=Payload(keyboard=Keyboard(vk=vk,flags=flags)))

def loaded_modules(pid):
    # Fetch module names only for this verified, owned process. No memory
    # contents are requested and no window pixels are captured.
    class Module(C.Structure):
        _fields_=[("size",W.DWORD),("moduleId",W.DWORD),("pid",W.DWORD),
                  ("globalUsage",W.DWORD),("processUsage",W.DWORD),
                  ("base",C.c_void_p),("length",W.DWORD),("module",W.HMODULE),
                  ("name",W.WCHAR*256),("path",W.WCHAR*260)]
    kernel=C.windll.kernel32
    kernel.CreateToolhelp32Snapshot.argtypes=[W.DWORD,W.DWORD]
    kernel.CreateToolhelp32Snapshot.restype=W.HANDLE
    kernel.Module32FirstW.argtypes=kernel.Module32NextW.argtypes=[W.HANDLE,C.POINTER(Module)]
    kernel.CloseHandle.argtypes=[W.HANDLE]
    snapshot=kernel.CreateToolhelp32Snapshot(8|16,pid)
    require(snapshot and snapshot!=W.HANDLE(-1).value, "Module enumeration unavailable")
    try:
        entry=Module(size=C.sizeof(Module))
        result=[]
        ok=kernel.Module32FirstW(snapshot,C.byref(entry))
        while ok:
            require(entry.pid == pid, "Not the owned island")
            result.append(entry.name)
            ok=kernel.Module32NextW(snapshot,C.byref(entry))
        require(dest.name.lower() in [n.lower() for n in result],"Missing EXE in module list")
        return result
    finally:
        kernel.CloseHandle(snapshot)
launcher=None
launcher_point=None
old_cursor=cursor()
h = None
process = launch()
try:
    report.update(pid=process.pid,created=process.create_time(),parent=process.ppid())
    h = wait("owned native HWND", lambda: USER.FindWindowW("Samewave.NativeIsland","Samewave Island"))
    require(verify(process) and owner(h)==process.pid, "Unexpected window process")
    wait("visible native island",lambda: USER.IsWindowVisible(h))
    box=rect(h)
    require(hit((box[0]+box[2])//2,box[1]+5)==h, "Visible center did not belong to owned island")
    require(not USER.GetPropW(h, "Samewave.QA.Scene"), "QA diagnostics active without flag")
    report.update(status="RED",hwnd=h,rect=box,qaDisabled=True)
    if "--foreground-launcher" in sys.argv:
        # Simulate a foreground GUI starting a second copy. The shell that
        # executes an unattended QA job may have no right to activate windows.
        launcher=qa["tk"].Tk()
        launcher.title("Samewave QA launcher")
        launcher.overrideredirect(True)
        launcher.attributes("-topmost",True)
        launcher.geometry("200x60+40+300")
        launcher.update()
        launcher_hwnd=USER.GetAncestor(launcher.winfo_id(),2)
        require(owner(launcher_hwnd)==os.getpid(),"Unexpected launcher owner")
        launcher_point=(140,330)
        require(cursor()==old_cursor and hit(*launcher_point)==launcher_hwnd,
                "Not an owned launcher point")
        require(USER.SetCursorPos(*launcher_point), "Cannot point to launcher")
        launcher.update()
        require(cursor()==launcher_point and owner(launcher_hwnd)==os.getpid() and
                hit(*launcher_point)==launcher_hwnd,"Launcher target changed")
        require(not any(USER.GetAsyncKeyState(k)<0 for k in (1,2,4,16,17,18,81,91,92)),
                "Existing input")
        click=(Input*2)(Input(0,Payload(mouse=Mouse(flags=2))),Input(0,Payload(mouse=Mouse(flags=4))))
        require(USER.SendInput(2,click,C.sizeof(Input))==2,"Cannot click owned launcher")
        def launcher_focused():
            launcher.update()
            return USER.GetForegroundWindow()==launcher_hwnd
        wait("Owned launcher foreground", launcher_focused, 3)
        report["launcherForeground"]=launcher_hwnd
    second=launch()
    report["secondPid"]=second.pid
    report["secondExitCode"]=second.wait(timeout=8)
    require(report["secondExitCode"]==0 and verify(process) and owner(h)==process.pid, "Second launch identity mismatch")
    def activated():
        if launcher is not None:
            launcher.update()
        return USER.GetForegroundWindow()==h
    wait("activation by second launch",activated,5)
    report["activated"]=True
    time.sleep(.8)
    require(verify(process),"Changed island identity")
    modules=loaded_modules(process.pid)
    browser=[m for m in modules if "webview" in m.lower() or "chrome" in m.lower() or "libcef" in m.lower()]
    children=[p.pid for p in process.children(recursive=True)]
    listening=[row.laddr.port for row in process.net_connections(kind="inet") if row.status == psutil.CONN_LISTEN]
    report.update(loadedModules=len(modules), browserModules=browser, children=children, ownedListeners=listening)
    require(not browser and not children and not listening, "Unexpected child, browser engine or listener")
    inputs=(Input*4)(key(0x11),key(0x51),key(0x51,2),key(0x11,2))
    require(verify(process) and owner(h)==process.pid, "Lost owned island")
    require(not any(USER.GetAsyncKeyState(k)<0 for k in (1,2,4,16,17,18,81,91,92)), "Existing input")
    require(USER.GetForegroundWindow()==h, "No key sent outside owned island")
    report["sentEvents"]=USER.SendInput(4,inputs,C.sizeof(Input))
    require(report["sentEvents"]==4, "Ctrl+Q input failed")
    report["exitCode"]=process.wait(timeout=6)
    require(report["exitCode"]==0 and not applications() and not listeners(port),"Exit incomplete")
    report.update(status="PASS",shutdown="Ctrl+Q via SendInput to foreground island",remainingApps=applications())
except Exception as exc:
    report["failure"]=str(exc)
    raise
finally:
    if process.poll() is None and verify(process):
        if h and owner(h)==process.pid:
            USER.PostMessageW(h,0x10,0,0)
            try: process.wait(timeout=6)
            except psutil.TimeoutExpired: pass
        if process.poll() is None:
            process.terminate()
            process.wait(timeout=6)
        report["cleanup"]="Owned fallback shutdown"
    if launcher is not None:
        launcher.destroy()
        if cursor()==launcher_point:
            USER.SetCursorPos(*old_cursor)
    (out/"results.json").write_text(json.dumps(report,indent=2),encoding="utf-8")
    print(json.dumps(report,indent=2))
