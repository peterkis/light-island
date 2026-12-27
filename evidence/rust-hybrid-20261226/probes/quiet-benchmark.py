# /// script
# requires-python = ">=3.11"
# dependencies = ["pillow>=10", "psutil>=6"]
# ///
"""Run the repository benchmark with a predeclared input exclusion.
Measurements and acceptance predicates remain in the four-mode driver.
No input is synthesized by this benchmark. No keystrokes are read.
"""
import ctypes as C
from ctypes import wintypes as W
import json
from pathlib import Path
import runpy
import sys
import time

root=Path(__file__).resolve().parents[3]
sys.path.insert(0,str(root/"scripts"))
driver=root/"scripts/compare-island-performance.py"
api=runpy.run_path(str(driver))
u=C.windll.user32
req=api["require"]
original_trial=api["trial"]
order=[]
attempts=[]
base=Path(sys.argv[sys.argv.index("--output")+1]).resolve()
req(not base.exists() and root/"evidence" in base.parents,"Use fresh evidence")
req("--baseline-rust" in sys.argv and "--desktop-motion" in sys.argv and "--smoke" not in sys.argv,"Full run only")


class LastInput(C.Structure):
    _fields_=[("size",W.DWORD),("tick",W.DWORD)]


def marker():
    v=LastInput()
    v.size=C.sizeof(v)
    req(u.GetLastInputInfo(C.byref(v)),"Cannot verify desktop activity")
    return int(v.tick)


def quiet():
    # No app is running while the test waits for a quiet desktop.
    began=time.monotonic()
    while True:
        req(not (base/"STOP").exists(),"Stopped by operator")
        latest=marker()
        if api["qa"]["desktop_ready"]() and ((C.windll.kernel32.GetTickCount()-latest)&0xffffffff)>=60000:
            return latest
        req(time.monotonic()-began<1200,"Desktop stayed busy")
        time.sleep(2)


def save():
    info={"driver":api["sha"](driver),"wrapper":api["sha"](Path(__file__)),
          "rule":"First attempt with unchanged Windows last-input marker and cursor at each scheduled position. Any numerical or setup failure without input aborts. No changes to acceptance checks. Any failed cleanup aborts.",
          "accepted":order,"attempts":attempts}
    (base/"quiet.json").write_text(json.dumps(info,indent=2),encoding="utf8")


def isolated_trial(name,exe,home,port,server,report,smoke):
    number=report["index"]
    while True:
        started=marker()
        slot=len(attempts)+1
        req(slot<=36,"Too many interrupted trials")
        where=home.parent/(home.name+"-attempt-%02d"%slot)
        before=quiet()
        trial=dict(report)
        event={"slot":slot,"index":number,"mode":name,"directory":where.name,
               "started":time.strftime("%FT%T%z"),"waitForQuiet":started!=before,
               "decision":"running"}
        attempts.append(event)
        save()
        cause=None
        try:
            original_trial(name,exe,where,port,server,trial,smoke)
        except Exception as exc:
            cause=exc
            event["failure"]=str(exc)
            tb=exc.__traceback__
            while tb:
                if tb.tb_frame.f_code.co_name=="trace_desktop":
                    state=tb.tb_frame.f_locals
                    event["snapshot"]={k:state[k] for k in ("opened","i","results","frame","lead","first","last","points") if k in state}
                tb=tb.tb_next
        event.update(ended=time.strftime("%FT%T%z"),inputChanged=marker()!=before,
                     pointerChanged=trial.get("cursorBefore")!=trial.get("cursorAfter"))
        event["privateDesktop"]=not api["qa"]["desktop_ready"]()
        external=event["inputChanged"] or event["pointerChanged"] or event["privateDesktop"]
        if not trial.get("cleanupPassed") or (cause and not external):
            event["decision"]="failed"
            report.update(trial)
            save()
            if cause:
                raise cause
            raise RuntimeError("Trial cleanup failed")
        if external:
            event["decision"]="excluded-input"
            event["original"]=trial
            save()
            print("EXCLUDED INPUT at position",number,name,flush=True)
            api["await_ready"]("Prior session disconnected",lambda:api["source_request"](port)["clients"]==0)
            continue
        req(trial["status"]=="PASS","Quiet trial failed")
        event["decision"]="accepted"
        report.update(trial)
        order.append(name)
        save()
        print("ACCEPTED",number,"/ 16",name,flush=True)
        return


if __name__=="__main__":
    quiet()
    api["main"].__globals__["trial"]=isolated_trial
    api["main"]()
    req(len(order)==16,"Incomplete schedule")
