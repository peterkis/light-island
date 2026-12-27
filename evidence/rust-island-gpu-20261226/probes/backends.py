# /// script
# requires-python = ">=3.11"
# dependencies = ["pillow>=10", "psutil>=6"]
# ///
"""Owned Windows backend and failover exercise. No desktop capture or physical input."""
import argparse
import json
import runpy
import sys
import time
from pathlib import Path

ROOT=Path(__file__).resolve().parents[3]
sys.path.insert(0,str(ROOT/"scripts"))
bench=runpy.run_path(str(ROOT/"scripts/compare-island-performance.py"))
qa=bench["qa"]
Run,USER,wait,require,applications,listeners,rect,sha=(
    qa[k] for k in ("Run","USER","wait","require","applications","listeners","rect","sha"))
Region,check_shape=bench["Region"],bench["check_shape"]


def exercise(run):
    run.start("island")
    run.await_qa("Online",2)
    h=run.h
    pid=run.verify("island").pid
    box=rect(h)
    scale=USER.GetDpiForWindow(h)/96
    run.launch_service()
    run.connected()
    # Wait for both application roles, then let the initial foreground
    # notifications drain before the controlled transition.
    wait("Independent workbench preview",lambda:any(p["role"]=="preview" for p in run.request()["clients"]),20,interval=.2)
    time.sleep(1.)
    run.connected()
    run.report["status"]="RED"
    region=Region()
    def shape(name):
        observations=[]
        run.report.setdefault("boundsHistory",[]).append(dict(name=name,observations=observations))
        def valid():
            observation=region.sample(h,pid)
            event=[run.qa("Scene"),run.qa("Settled"),run.qa("Renderer"),bool(USER.IsWindowVisible(h)),observation,rect(h)==box]
            if not observations or observations[-1]!=event:
                observations.append(event)
            if check_shape(observation,scale,name) and rect(h)==box and run.qa("Settled")==1:
                return observation
        return wait("Native geometry "+name,valid)
    try:
        idle=shape("idle")
        run.await_qa("Liquid",2 if run.liquid else 1)
        def toggle(expected):
            require(qa["owner"](h)==run.verify("island").pid,"Island owner changed")
            # Invoke only the test process's tray command, no system input.
            require(USER.PostMessageW(h,0x111,4,0),"Style command refused")
            run.await_qa("Liquid",expected)
            require(rect(h)==box,"Style switch replaced the surface")
        toggle(1 if run.liquid else 2)
        toggle(2 if run.liquid else 1)
        was_gpu=run.qa("GpuFrames")
        run.send("view",mode="timer")
        run.await_qa("Scene",4)
        rich=shape("rich")
        expected={"cpu":2,"auto":1,"gpu":1,"no-device":3,"device-loss":3}[run.renderer]
        run.await_qa("Renderer",expected)
        if expected==1:
            require(run.qa("GpuFrames")>was_gpu and run.qa("GpuiFrames")>0 and run.qa("FilterFrames")>0,
                    "GPUI did not present and filter")
        elif run.renderer=="device-loss":
            require(was_gpu>0 and run.qa("GpuFailure")==0x887A0005, "Not an in-flight device loss")
        elif run.renderer=="no-device":
            require(not was_gpu and run.qa("GpuFailure")==0x887A0004, "Not a device initialization fallback")
        else:
            require(not run.qa("GpuFrames") and not run.qa("GpuiFrames"),"Unexpected GPU presentation")
        exstyle=USER.GetWindowLongW(h,-20)&0xffffffff
        require(exstyle&0x08280088=={1:0x08200088,2:0x08080088,3:0x08280088}[expected],"Window style")
        run.passed("same HWND and native renderer", hwnd=h,box=box,initial=idle,expanded=rich,
                   beforeGpuFrames=was_gpu,afterGpuFrames=run.qa("GpuFrames"),
                   renderer=expected,style=hex(exstyle))
        run.send("view",mode="compact")
        run.await_qa("Scene",1)
        shape("idle")
        run.send("preferences",settings={"reduced":True})
        run.await_qa("Motion",2)
        if not run.liquid: toggle(3)
        else: run.await_qa("Liquid",3)
        run.send("view",mode="timer")
        run.await_qa("Scene",4)
        shape("rich")
        run.send("preferences",settings={"reduced":False})
        run.await_qa("Motion",1)
        run.await_qa("Liquid",2)
        if not run.liquid:toggle(1)
        run.passed("tray style, full and reduced policies applied")
        run.send("personal",command="start",duration=300000)
        deadline=run.deadline()
        run.send("view",mode="compact")
        run.await_qa("Scene",2)
        compact=shape("compact")
        toggle(1 if run.liquid else 2)
        toggle(2 if run.liquid else 1)
        require(run.deadline()==deadline,"Tray command changed a timer")
        run.send("scenario",scenario="S04",labVariant="extended")
        run.send("view",mode="open",scenario="S04")
        run.await_qa("Lab",3)
        run.await_qa("Report",3)
        run.await_qa("Settled",1)
        run.send("configure",settings={"privacy":True})
        run.await_qa("Lab",1)
        run.await_qa("Report",1)
        run.send("reset")
        require(run.deadline()==deadline,"Source event rewrote a personal deadline")
        run.passed("compact timer and report revocation",compact=compact)
        run.stop("workbench")
        run.await_qa("Online",2)
        require(run.deadline()==deadline and rect(h)==box,"Disconnect changed island")
        require(run.qa("Renderer")==expected,"Renderer changed")
        run.passed("no timer or window loss after disconnect")
        run.stop("island")
    finally:
        region.close()


def main():
    p=argparse.ArgumentParser()
    p.add_argument("out",type=Path)
    p.add_argument("--port",type=int,default=17324,choices=range(17323,17333))
    p.add_argument("--modes",nargs="+",default=["auto","cpu","no-device","device-loss","liquid"],
                   choices=["auto","cpu","gpu","no-device","device-loss","liquid"])
    args=p.parse_args()
    base=args.out.resolve()
    require(ROOT/"evidence" in base.parents and not base.exists(),"Use new evidence")
    for mode in args.modes:
        require(not applications() and not listeners(args.port)
                and not USER.FindWindowW("Samewave.NativeIsland",None),"Existing app or port, untouched")
        run=Run(base/mode,args.port,False,"gpu" if mode=="liquid" else mode,mode=="liquid")
        run.report.update(capture="none",driverSHA256=sha(Path(__file__)),
            exclusions=["screen pixels","DWM delivery","focus and physical input","other machines","real clinical data"])
        run.save()
        try:
            exercise(run)
            run.report["status"]="PASS"
        except Exception as error:
            run.report.update(status="RED",failure=str(error))
            raise
        finally:
            run.cleanup()
            if run.report.get("cleanupIssues") or run.report.get("remainingApps",True) or run.report.get("remainingListeners",True):
                run.report["status"]="CLEANUP_FAILURE"
            run.save()
        require(run.report["status"]=="PASS","Owned QA failed")
        print("PASS",mode,flush=True)


if __name__=="__main__":
    main()
