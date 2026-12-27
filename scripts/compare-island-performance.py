# /// script
# requires-python = ">=3.11"
# dependencies = ["pillow>=10", "psutil>=6"]
# ///
"""Compare the owned Windows desktop clients under the same synthetic source.

Run on an idle, interactive Windows desktop. The old executable must match
the archived Tauri release. Build the Rust release before running this tool.
No keyboard or pointer input. Optional --desktop-motion observes only a
synthetic plate and owned island during a separate set of transitions.
"""
import argparse
import ctypes as C
from ctypes import wintypes as W
import http.client
import json
import os
from pathlib import Path
import runpy
import shutil
import statistics
import subprocess
import sys
import time
import tkinter as tk
import zlib

import psutil

ROOT = Path(__file__).resolve().parents[1]
qa = runpy.run_path(str(ROOT / "scripts/qa-native-rust.py"))
USER, GDI, owner, windows, applications, listeners, rect, require, sha = (
    qa[n] for n in ("USER", "GDI", "owner", "windows", "applications", "listeners", "rect", "require", "sha")
)
GDI.GetRgnBox.argtypes = [W.HANDLE, C.POINTER(W.RECT)]
GDI.GetRegionData.argtypes = [W.HANDLE, W.DWORD, C.c_void_p]
GDI.GetRegionData.restype = W.DWORD
BASELINE = "d48b1c0a4260125f9a9fa60e993cddeb1397c90c33d2301a782bc74ad1fff71a"
DEBUG_PORT = 9223
clock = time.perf_counter
MIB = 1024**2
LOGICAL = psutil.cpu_count()
# Connect only after the parent verifies that the new WebView tree owns 9223.
# The observer disconnects before the timed windows. No devtools sampling.
OBSERVE = """
const {chromium} = require('@playwright/test');
(async()=>{
  const browser=await chromium.connectOverCDP('http://127.0.0.1:9223',{timeout:6000});
  try{
    const pages=browser.contexts().flatMap(c=>c.pages()).filter(p=>{
      const u=new URL(p.url());
      return ['http:','https:'].includes(u.protocol) && u.host==='tauri.localhost'
        && u.pathname==='/clinical.html' && u.searchParams.get('view')==='island';
    });
    if(pages.length!==1)throw Error("Unexpected Tauri page set");
    const p=pages[0];
    if(process.argv[1]==='exit'){
      await p.evaluate(()=>{setTimeout(()=>window.__TAURI_INTERNALS__.invoke('qa_exit'),80)});
      return;
    }
    await p.waitForFunction(()=>{
      const h=document.querySelector('.ci-host');
      return h?.dataset.connection==='online' && h.dataset.motionPhase==='settled'
        && document.querySelector('.ci-anchor')?.dataset.motion==='full';
    },undefined,{timeout:8000});
    const state=await p.evaluate(()=>{
      const h=document.querySelector('.ci-host').dataset;
      const a=document.querySelector('.ci-anchor').dataset;
      return {mode:a.motion,preference:a.motionPreference,reason:a.motionReason,
        online:h.connection,surface:h.surface,native:h.native,timer:h.timerStatus,phase:h.motionPhase,
        mediaReduced:matchMedia('(prefers-reduced-motion:reduce)').matches};
    });
    console.log(JSON.stringify(state));
  } finally {await browser.close()}
})().catch(e=>{console.error(e.message);process.exitCode=1});
"""


def await_ready(description, probe, seconds=12, interval=.02):
    until = clock()+seconds
    while clock() < until:
        value = probe()
        if value:
            return value
        time.sleep(interval)
    raise TimeoutError(description)


def source_request(port, body=None):
    conn = http.client.HTTPConnection("127.0.0.1", port, timeout=3)
    try:
        if body is None:
            conn.request("GET", "/api/health")
        else:
            conn.request("POST", "/api/push", json.dumps(body), {"Content-Type": "application/json"})
        r = conn.getresponse()
        data = json.load(r)
        if body is None:
            require(r.status == 200 and data.get('name') == 'samewave-synthetic-demo', 'Unexpected server')
        else:
            require(r.status == 202 and data.get('accepted') and data.get('prototypeOnly'), 'Command rejected')
        return data
    finally:
        conn.close()


def percentage(part, whole):
    return round(100*part/whole, 4)


def describe(series):
    if not series:
        return None
    data = sorted(series)
    return {"n":len(data), "mean":round(statistics.mean(data),3),
            "median":round(statistics.median(data),3), "p95":round(data[(len(data)*95-1)//100],3),
            "min":round(data[0],3), "max":round(data[-1],3)}


def private_bytes(mem):
    # Windows psutil exposes PROCESS_MEMORY_COUNTERS_EX.PrivateUsage.
    return mem.private


def process_tree(p):
    samples = {}
    for member in [p]+p.children(recursive=True):
        try:
            with member.oneshot():
                times, mem = member.cpu_times(), member.memory_info()
                key = f"{member.pid}:{member.create_time():.6f}"
                samples[key] = {"pid":member.pid, "ppid":member.ppid(), "name":member.name(),
                                "created":member.create_time(), "cpu":times.user+times.system,
                                "ws":mem.rss, "private":private_bytes(mem)}
        except psutil.NoSuchProcess:
            if member == p:
                raise
    return samples


def identity(p, record):
    return (p.is_running() and p.poll() is None and p.ppid()==os.getpid()
            and p.create_time()==record["created"] and Path(p.exe())==Path(record["exe"]))


def confirm_debug(p, record):
    require(identity(p,record), "Client no longer owned")
    ports = listeners(DEBUG_PORT)
    owned = {q.pid for q in p.children(recursive=True) if q.name().lower() == 'msedgewebview2.exe'
             and q.create_time() >= record["created"]-.001}
    if not ports:
        return False
    require(ports.issubset(owned), "Debug listener not in owned WebView tree")
    record["debugListenerPids"] = sorted(ports)
    return True


def inspect_original(p, record, mode):
    require(confirm_debug(p,record), "Missing owned listener")
    result = subprocess.run(["node","-e",OBSERVE,mode], cwd=ROOT, capture_output=True, text=True,
                            encoding='utf8', timeout=22, creationflags=subprocess.CREATE_NO_WINDOW)
    require(result.returncode==0, "Tauri QA "+mode+" failed: "+result.stderr[:250])
    if mode!="exit":
        return json.loads(result.stdout)


class Region:
    def __init__(self):
        self.handle = GDI.CreateRectRgn(0,0,0,0)
        require(self.handle, "Cannot allocate HRGN")
        self.buffer = C.create_string_buffer(131072)
        self.box = W.RECT()

    def sample(self, hwnd, pid):
        require(owner(hwnd)==pid, "Window owner changed")
        if not USER.IsWindowVisible(hwnd) or USER.GetWindowRgn(hwnd,self.handle)<=1:
            return None
        if GDI.GetRgnBox(self.handle, C.byref(self.box))<=1:
            return None
        length = GDI.GetRegionData(self.handle, len(self.buffer), self.buffer)
        require(0<length<=len(self.buffer), "No region bytes")
        return (self.box.right-self.box.left, self.box.bottom-self.box.top,
                zlib.crc32(memoryview(self.buffer)[:length]))

    def close(self):
        GDI.DeleteObject(self.handle)


def check_shape(observation, scale, state):
    if not observation:
        return False
    w, h = observation[:2]
    w, h = w/scale, h/scale
    return {"idle":110<=w<=165 and 28<=h<=45,
            "rich":360<=w<=430 and 155<=h<=185,
            "compact":255<=w<=310 and 30<=h<=48}[state]


def record_resources(proc, seconds, action=None, gpu=None):
    rows = []
    if gpu:
        gpu.sample({proc.pid})  # Start a new interval, discarding transition activity.
    start = clock()
    next_sample = 0.
    pending = list(action or [])
    while True:
        elapsed = clock()-start
        if elapsed >= next_sample:
            tree = process_tree(proc)
            sample = dict(ms=round((clock()-start)*1000,3),processes=tree)
            rows.append(sample)
            if gpu:
                sample["gpu"] = gpu.sample({p["pid"] for p in tree.values()})
            if elapsed >= seconds:
                break
            next_sample = min(seconds,next_sample+.25)
        while pending and clock()-start >= pending[0][0]:
            _, call = pending.pop(0)
            call()
        time.sleep(max(0.,min(next_sample,pending[0][0] if pending else seconds)-(clock()-start)))
    require(not pending, "Incomplete actions")
    elapsed = (rows[-1]["ms"]-rows[0]["ms"])/1000
    identities = set().union(*(row["processes"] for row in rows))
    churn = any(set(row["processes"])!=identities for row in rows)
    def group(name, match):
        cpu, commit, ws = 0.,[],[]
        for key in identities:
            observations = [row["processes"][key] for row in rows if key in row["processes"]]
            if match(observations[0]):
                cpu += max(0.,observations[-1]["cpu"]-observations[0]["cpu"])
        for row in rows:
            matches = [q for q in row["processes"].values() if match(q)]
            commit.append(sum(q["private"] for q in matches)/MIB)
            ws.append(sum(q["ws"] for q in matches)/MIB)
        return name, {"cpuSeconds":cpu,"cpuOneCorePct":percentage(cpu,elapsed),
                      "cpuMachinePct":percentage(cpu,elapsed*LOGICAL),
                      "privateMiB":describe(commit),"workingSetMiB":describe(ws)}
    result = {"seconds":round(elapsed,3),"samples":rows,"churn":churn,
            "maxProcesses":max(len(r["processes"]) for r in rows),
            "metrics":dict([group("tree",lambda _:True),group("host",lambda q:q["pid"]==proc.pid),
                            group("webview",lambda q:q["name"].lower()=="msedgewebview2.exe")])}
    if gpu:
        observations = [r["gpu"] for r in rows[1:]]
        periods = [b["ms"]-a["ms"] for a,b in zip(rows,rows[1:])]
        result["gpu"] = {
            "busiestEnginePct": sum(t*r["busiestEnginePct"] for t,r in zip(periods,observations))/sum(periods),
            "samplesWithEngines": sum(r["engineInstances"]>0 for r in observations),
            "samplesWithMemory": sum(r["sharedInstances"]>0 for r in observations),
            **{k:describe([r[k] for r in observations]) for k in ("committedMiB","dedicatedMiB","sharedMiB")}
        }
    return result


def trace_region(hwnd, proc, region, scale, command, expanded, duration):
    initial = region.sample(hwnd,proc.pid)
    require(check_shape(initial,scale,"idle" if expanded else "rich"), "Unexpected initial shape")
    t0 = clock()
    command()
    response = (clock()-t0)*1000
    history, misses, gaps = [],0,[]
    last, when = initial, t0
    while clock()-t0 < duration:
        state = region.sample(hwnd,proc.pid)
        now = clock()
        gaps.append(1000*(now-when))
        when=now
        if not state:
            misses+=1
        elif last!=state:
            history.append([round(1000*(now-t0),3),*state])
            last=state
        time.sleep(.003)
    target = "rich" if expanded else "idle"
    require(check_shape(last,scale,target) and len(history)>=3, f"No full {target} transition: {last}")
    early = [x[0] for x in history if x[0]<=500]
    return dict(direction='open' if expanded else 'close', initial=initial,final=last,
                responseMs=round(response,3),firstChangedMs=history[0][0],lastChangedMs=history[-1][0],
                changes=history,first500msCount=len(early),polls=len(gaps),misses=misses,
                pollMs=describe(gaps[1:]),intervalMs=[round(b-a,3) for a,b in zip(early,early[1:])])


def trace_desktop(hwnd, proc, scale, command, smoke, observer_sha):
    """Separate from the CPU / WDDM resource windows and the HRGN observations."""
    observer=ROOT/"native-island/target/release/examples/motion_trace.exe"
    require(sha(observer)==observer_sha, "Observer binary changed")
    foreground=USER.GetForegroundWindow()
    root=tk.Tk()
    root.title("Samewave synthetic motion witness")
    root.overrideredirect(True)
    root.attributes("-topmost",True)
    mid=USER.GetSystemMetrics(0)//2
    root.geometry(f"{round(512*scale)}x{round(238*scale)}+{mid-round(256*scale)}+0")
    root.configure(bg="#dbe5e8")
    root.update()
    plate=USER.GetAncestor(root.winfo_id(),2)
    require(owner(plate)==os.getpid(), "Unexpected motion witness")
    results=[]
    try:
        for i in range(2 if smoke else 4):
            opened=i%2==0
            require(owner(hwnd)==proc.pid and proc.is_running() and owner(plate)==os.getpid(),
                    "Lost motion witness")
            USER.SetWindowPos(plate,W.HWND(-1),0,0,0,0,0x13)
            USER.SetWindowPos(hwnd,W.HWND(-1),0,0,0,0,0x13)
            root.update()
            time.sleep(.16)
            root.update()
            require(USER.IsWindowVisible(hwnd) and owner(hwnd)==proc.pid, "Island hidden before sample")
            with subprocess.Popen([str(observer),str(hwnd),str(proc.pid),str(plate),str(os.getpid())],
                                  cwd=ROOT,stdout=subprocess.PIPE,stderr=subprocess.PIPE,
                                  text=True,creationflags=subprocess.CREATE_NO_WINDOW) as child:
                ready=child.stdout.readline().strip()
                if not ready.startswith("READY "):
                    raise RuntimeError("DXGI observer not ready: "+child.stderr.read(1024))
                start=C.c_longlong()
                require(C.windll.kernel32.QueryPerformanceCounter(C.byref(start)), "QPC unavailable")
                command(opened)
                out,err=child.communicate(timeout=10)
                require(child.returncode==0,"DXGI witness failed: "+err[:512])
            frame=json.loads(out)
            require(frame["dpi"]==round(96*scale),"Observer DPI mismatch")
            lead=1000*(start.value-frame["qpc"])/frame["frequency"]
            require(0<=lead<=120,"Delayed handoff to motion witness")
            first,last=frame["initial"]/scale,frame["final"]/scale
            if not opened:
                first,last=last,first
            require(110<=first<=165 and 350<=last<=410,
                    f"Wrong visible motion endpoints {first} {last}")
            points=[(us/1000-lead,w) for us,w,_ in frame["changesUsWidthAccumulated"]
                    if 0<=us/1000-lead<=500]
            require(len({w for _,w in points})>=3, "Missing visible intermediate frames")
            frame.update(direction="open" if opened else "close",handoffMs=lead,first500msCount=len(points),
                         firstChangedMs=points[0][0],intervalMs=[b-a for (a,_),(b,_) in zip(points,points[1:])])
            results.append(frame)
        return results
    finally:
        restore=USER.GetForegroundWindow()==plate
        root.destroy()
        if restore and foreground and USER.IsWindow(foreground):
            USER.SetForegroundWindow(foreground)


def trial(name, exe, home, port, server, report, smoke):
    original = name=="original"
    temp = home/"temp"
    roaming = temp/"roaming"/"local.samewave.island.prototype"
    roaming.mkdir(parents=True)
    (roaming/"motion-preference.json").write_text('"full"',encoding="utf-8")
    (temp/"local").mkdir()
    env = dict(os.environ,TEMP=str(temp),TMP=str(temp),APPDATA=str(temp/"roaming"),
               LOCALAPPDATA=str(temp/"local"),ISLAND_DEMO_PORT=str(port),
               ISLAND_DEMO_URL=f"ws://127.0.0.1:{port}/events")
    def source_ready():
        require(server.poll() is None and listeners(port)=={server.pid}, "Synthetic source changed")
    def post(kind,**kw):
        require(server.poll() is None, "Synthetic source not running")
        source_request(port,{"type":"clinical:"+kind, **kw})
    source_ready()
    require(qa["desktop_ready"](), "Need an unlocked interactive desktop for comparable windows")
    require(not applications() and not listeners(DEBUG_PORT), "Client or listener already running")
    require(source_request(port)["clients"]==0, "Occupied synthetic service")
    post("reset")
    startup=subprocess.STARTUPINFO()
    startup.dwFlags=subprocess.STARTF_USESHOWWINDOW
    startup.wShowWindow=subprocess.SW_HIDE
    flag="--qa-cdp" if original else "--qa-native"
    flags=[flag]
    if name in ("cpu","gpu"):
        flags.append("--renderer="+name)
    report.update(client=name,exe=str(exe),sha256=sha(exe),flag=flag,started=time.strftime("%FT%T%z"),
                  cursorBefore=qa["cursor"](),status="SETUP_FAILURE")
    region=Region()
    h=None
    t0=clock()
    report["flags"]=flags
    counters=None
    proc=psutil.Popen([str(exe),*flags],cwd=ROOT,env=env,startupinfo=startup)
    try:
        created=proc.create_time()
        report.update(pid=proc.pid,parent=proc.ppid(),created=created)
        require(identity(proc,report), "Lost client")
        def detect():
            require(proc.poll() is None, "Client exited during startup")
            for handle in windows(proc.pid):
                box=rect(handle)
                if box[2]-box[0]<400 or not USER.IsWindowVisible(handle):
                    continue
                dpi=USER.GetDpiForWindow(handle)
                if dpi and check_shape(region.sample(handle,proc.pid),dpi/96,"idle"):
                    return handle
            return None
        h=await_ready("First visible S0 input region",detect,30,.002)
        report.update(firstRegionMs=round(1000*(clock()-t0),3),hwnd=h,canvas=rect(h),dpi=USER.GetDpiForWindow(h))
        scale=report["dpi"]/96
        def qa_value(key):
            require(owner(h)==proc.pid,"Lost app window")
            return USER.GetPropW(h,"Samewave.QA."+key) or 0
        if original:
            await_ready("Owned Tauri QA endpoint",lambda:confirm_debug(proc,report))
            report["motion"]=inspect_original(proc,report,"read")
            require(report["motion"]["native"]=="true","Expected native reference")
        else:
            await_ready("Connected Rust client",lambda:qa_value("Online")==1 and qa_value("Settled")==1)
            require(qa_value("Motion")==1 and qa_value("Scene")==1,"Rust scene is not full idle")
            if name in ("cpu","gpu","hybrid"):
                # Scene and connection diagnostics precede the first present.
                # Wait for the presentation result without admitting fallback.
                report["renderer"] = await_ready("First renderer diagnostic",lambda:qa_value("Renderer"))
                require(report["renderer"] == (1 if name=="gpu" else 2), "Wrong Rust renderer")
                if name=="hybrid":
                    require(not qa_value("BusinessStarts") and not qa_value("BusinessPid"),"Unexpected helper at idle")
            report["motion"]={"mode":"full","preference":"full","online":"online","surface":"idle",
                              "diagnostics":{"Motion":qa_value("Motion"),"Online":qa_value("Online")}}
        require(report["motion"]["mode"]=="full" and report["motion"]["online"]=="online" and
                report["motion"]["surface"]=="idle","Motion/connection mismatch")
        source_ready()
        require(source_request(port)["clients"]==1, "Expected one client")
        time.sleep(1.5)
        require(check_shape(region.sample(h,proc.pid),scale,"idle"), "Idle did not settle")
        tree=process_tree(proc)
        report["initialProcesses"]=tree
        if original:
            require(any(p["name"].lower()=="msedgewebview2.exe" for p in tree.values()),"Missing WebView")
            report["webViewRuntime"]=next(Path(q.exe()).parent.name for q in proc.children(recursive=True)
                                          if q.name().lower()=="msedgewebview2.exe")
        else:
            require(len(tree)==1, "Unexpected child of Rust client")
        report["status"]="RED"
        phases=report["phases"]={}
        if name!="rust" and report.get("gpuCounters"):
            from island_gpu_counters import GpuCounters
            counters=GpuCounters()
        phases["idle"]=record_resources(proc,1. if smoke else 6.,gpu=counters)
        commands=[]
        def view(expand):
            post("view",mode="timer" if expand else "compact")
        def action(expand):
            shape=region.sample(h,proc.pid)
            require(check_shape(shape,scale,"idle" if expand else "rich"),f"Unexpected pre-action region {shape}")
            commands.append({"expand":expand,"before":shape,"elapsedMs":round((clock()-start)*1000,2)})
            view(expand)
        source_ready()
        cycles=1 if smoke else 3
        step=1.35
        start=clock()
        phases["openClose"]=record_resources(proc,step*cycles*2,
            [(i*step,lambda expand=i%2==0:action(expand)) for i in range(cycles*2)],gpu=counters)
        report["commands"]=commands
        require(check_shape(region.sample(h,proc.pid),scale,"idle"),"Missed close")
        # Measure region changes separately so fast GDI reads don't affect resource windows.
        report["traces"]=[]
        for i in range(2 if smoke else 6):
            source_ready()
            report["traces"].append(trace_region(h,proc,region,scale,lambda:view(i%2==0),i%2==0,step))
        if report.get("observerSHA256"):
            source_ready()
            report["desktop"]=trace_desktop(h,proc,scale,view,smoke,report["observerSHA256"])
        post("personal",command="start",duration=300000)
        time.sleep(.32)
        view(False)
        time.sleep(1.45)
        compact=region.sample(h,proc.pid)
        report["compact"]=compact
        require(check_shape(compact,scale,"compact"),f"Expected compact timer, got {compact}")
        if not original:
            require(qa_value("Timer")==2, "Rust timer not running")
        phases["countdown"]=record_resources(proc,1. if smoke else 6.,gpu=counters)
        require(check_shape(region.sample(h,proc.pid),scale,"compact"),"Compact scene dropped")
        if original:
            report["timerEnd"]=inspect_original(proc,report,"read")
            require(report["timerEnd"]["timer"]=="running" and report["timerEnd"]["mode"]=="full",
                    "Reference timer not running with full motion")
        else:
            require(qa_value("Timer")==2 and qa_value("Motion")==1, "Rust timer or mode changed")
            if name in ("cpu","gpu","hybrid"):
                require(report["renderer"]==qa_value("Renderer") and not qa_value("GpuFailure"),
                        "Unexpected renderer fallback")
                report["presented"]=qa_value("GpuFrames")
                report["gpuiBodies"]=qa_value("GpuiFrames")
                report["filtered"]=qa_value("FilterFrames")
                if name=="gpu":
                    require(report["presented"]>=report["filtered"]>0,"No hardware filters")
                    require(report["presented"]>=report["gpuiBodies"]>0,"Missing GPUI body rendering")
                else:
                    require(not report["presented"] and not report["filtered"] and not report["gpuiBodies"],
                            "GPU active in CPU trial")
        if name=="hybrid":
            require(not qa_value("BusinessStarts") and not qa_value("BusinessPid") and
                    all(p["maxProcesses"]==1 for p in phases.values()),"Unexpected background business process")
        if counters and name=="gpu":
            require(phases["openClose"]["gpu"]["samplesWithEngines"]>0, "No GPU engine samples")
        post("personal",command="end")
        report["status"]="PASS"
    finally:
        if counters:
            counters.close()
        region.close()
        report["cursorAfter"]=qa["cursor"]()
        if proc.poll() is None and identity(proc,report):
            require(sha(exe)==report["sha256"],"Application binary changed")
            procs=proc.children(recursive=True)
            report["preExitPids"]=[p.pid for p in procs]
            try:
                if original:
                    inspect_original(proc,report,"exit")
                else:
                    if not h:
                        h=next(iter(windows(proc.pid)),None)
                    require(h and owner(h)==proc.pid and USER.PostMessageW(h,0x10,0,0),"WM_CLOSE failed")
                report["exitCode"]=proc.wait(timeout=15)
                report["shutdown"]="qa_exit" if original else "WM_CLOSE"
            except Exception as error:
                report["shutdownError"]=str(error)
                if identity(proc,report):
                    proc.terminate()
                    report.update(exitCode=proc.wait(timeout=10),shutdown="forced owned fallback")
            _,alive=psutil.wait_procs(procs,timeout=10)
            report["survivors"]=[p.pid for p in alive]
        report["remainingApps"]=applications()
        report["remainingDebug"]=sorted(listeners(DEBUG_PORT))
        report["profileDirsAfterExit"]=len(list((temp/"samewave-island-prototype").glob('session-*')))
        report["cleanupPassed"]=not (report["remainingApps"] or report["remainingDebug"] or
              report.get("survivors") or report.get("shutdownError") or report.get("exitCode")!=0)
    require(report["cleanupPassed"],"Incomplete owned client cleanup")
    await_ready("Source disconnect",lambda:source_request(port)["clients"]==0)
    print(name,report["firstRegionMs"],{k:(v['metrics']['tree']['cpuMachinePct'],v['metrics']['tree']['privateMiB']['mean']) for k,v in phases.items()},flush=True)


def main():
    ap=argparse.ArgumentParser(description=__doc__)
    ap.add_argument("--reference",type=Path,required=True)
    ap.add_argument("--candidate",type=Path,required=True)
    ap.add_argument("--candidate-sha",required=True)
    ap.add_argument("--output",type=Path,required=True)
    ap.add_argument("--port",type=int,default=17331,choices=range(17323,17333))
    ap.add_argument("--smoke",action="store_true")
    ap.add_argument("--three-way",action="store_true",
                    help="Test the archived original, CPU and strict GPU. Sample WDDM counters.")
    ap.add_argument("--baseline-rust",type=Path,
                    help="Pinned round 35 release. Compare its CPU/GPU modes with WebView and today's hybrid default.")
    ap.add_argument("--desktop-motion",action="store_true",
                    help="Also sample actual desktop changes above a verified synthetic backing plate.")
    args=ap.parse_args()
    out=args.output.resolve()
    require((ROOT/"evidence").resolve() in out.parents and not out.exists(), "Use a new evidence directory")
    require(not applications() and not listeners(args.port) and not listeners(DEBUG_PORT),"Existing app or listener, nothing touched")
    binaries={"original":args.reference.resolve(),"rust":args.candidate.resolve()}
    if args.baseline_rust:
        previous=args.baseline_rust.resolve()
        require(sha(previous)=="19056d2a049a3c65c8424ec4e6d9ba3e3e8f883cd897c6435ce9eb5c1380293f",
                "Expected preserved round 35 release")
        binaries.update(cpu=previous,gpu=previous,hybrid=binaries["rust"])
    elif args.three_way:
        binaries.update(cpu=binaries["rust"],gpu=binaries["rust"])
    require(sha(binaries["original"])==BASELINE,"Expected archived Tauri release")
    require(sha(binaries["rust"])==args.candidate_sha.lower() and
            sha(ROOT/"dist/desktop/samewave-island.exe")==args.candidate_sha.lower(),"Expected current release")
    source=ROOT/"server/demo-server.mjs"
    out.mkdir(parents=True)
    report={"status":"SETUP_FAILURE","smoke":args.smoke,"started":time.strftime("%FT%T%z"),
            "logicalCPUs":LOGICAL,"physicalCPUs":psutil.cpu_count(logical=False),
            "display":[USER.GetSystemMetrics(0),USER.GetSystemMetrics(1)],
            "windows":sys.getwindowsversion().build,"source":str(source),"sourceSHA256":sha(source),"port":args.port,
            "probeSHA256":sha(Path(__file__)),"qaSHA256":sha(ROOT/"scripts/qa-native-rust.py"),
            "trialOrder":["original","rust"] if args.smoke else ["original","rust","rust","original"]*2,
            "trials":[]}
    if args.baseline_rust:
        # Four balanced blocks. Every pair of different clients occurs in
        # each order, and every client occupies every position once.
        report["trialOrder"]=["original","cpu","gpu","hybrid"] if args.smoke else [
            "original","cpu","hybrid","gpu", "cpu","gpu","original","hybrid",
            "gpu","hybrid","cpu","original", "hybrid","original","gpu","cpu"]
        report["counterSHA256"]=sha(ROOT/"scripts/island_gpu_counters.py")
    elif args.three_way:
        # Balance both launch position and predecessor across all permutations.
        report["trialOrder"]=["original","cpu","gpu"] if args.smoke else [
            "original","cpu","gpu", "gpu","cpu","original",
            "cpu","gpu","original", "original","gpu","cpu",
            "gpu","original","cpu", "cpu","original","gpu"]
        report["counterSHA256"]=sha(ROOT/"scripts/island_gpu_counters.py")
    if args.desktop_motion:
        report["observerSHA256"]=sha(ROOT/"native-island/target/release/examples/motion_trace.exe")
    def save():
        (out/"results.json").write_text(json.dumps(report,ensure_ascii=False,indent=2),encoding="utf8")
    server=psutil.Popen(["node",str(source)],cwd=ROOT,env=dict(os.environ,ISLAND_DEMO_PORT=str(args.port)),
                        creationflags=subprocess.CREATE_NO_WINDOW,stdout=subprocess.DEVNULL)
    try:
        report.update(sourcePid=server.pid,sourceCreated=server.create_time(),sourceParent=server.ppid())
        await_ready("Owned synthetic listener",lambda:listeners(args.port)=={server.pid})
        require(source_request(args.port)["clients"]==0,"Unexpected client")
        report["status"]="RED"
        for i,name in enumerate(report['trialOrder']):
            sample={"index":i+1,"client":name,"gpuCounters":bool(args.three_way or args.baseline_rust)}
            if args.desktop_motion:
                sample["observerSHA256"]=report["observerSHA256"]
            report["trials"].append(sample)
            home=out/f"{i+1:02}-{name}"
            try:
                trial(name,binaries[name],home,args.port,server,sample,args.smoke)
            finally:
                save()
            time.sleep(.75)
        require(len(set(t["dpi"] for t in report["trials"]))==1,"DPI changed during run")
        report["status"]="PASS"
    except Exception as error:
        report["failure"]=str(error)
        raise
    finally:
        if server.poll() is None and server.is_running() and server.ppid()==os.getpid() and server.create_time()==report["sourceCreated"]:
            server.terminate()
            report["sourceExitCode"]=server.wait(timeout=8)
        report.update(remainingListeners=sorted(listeners(args.port)|listeners(DEBUG_PORT)),remainingApps=applications())
        if report["remainingListeners"] or report["remainingApps"]:
            report["status"]="RED"
        report["ended"]=time.strftime("%FT%T%z")
        save()
    require(report["status"]=="PASS","Benchmark or cleanup failed")


if __name__=="__main__":
    main()

