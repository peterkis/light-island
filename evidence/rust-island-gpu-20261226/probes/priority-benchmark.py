# /// script
# requires-python = ">=3.11"
# dependencies = ["pillow>=10", "psutil>=6"]
# ///
"""Give the independent DXGI sampler a chance to acquire each display update.
Only this process's short-lived observer gets a different scheduling class.
Keep the measured apps, resource windows, sampling time and assertions intact.
"""
import json
from pathlib import Path
import runpy
import subprocess
import types
import psutil

job=runpy.run_path(str(Path(__file__).with_name("quiet-benchmark.py")))
api=job["api"]
required=api["require"]
base=job["base"]
original=api["trace_desktop"]
sampler=job["root"]/"native-island/target/release/examples/motion_trace.exe"
seen=[]


class Observer:
    CREATE_NO_WINDOW=subprocess.CREATE_NO_WINDOW
    PIPE=subprocess.PIPE

    @staticmethod
    def Popen(args,**kwargs):
        required(Path(args[0]).resolve()==sampler and len(args)==5,"Unexpected observer")
        required(kwargs["creationflags"]==subprocess.CREATE_NO_WINDOW,"Unexpected observer flags")
        kwargs["creationflags"]|=subprocess.ABOVE_NORMAL_PRIORITY_CLASS
        child=subprocess.Popen(args,**kwargs)
        try:
            proc=psutil.Process(child.pid)
            required(Path(proc.exe())==sampler and proc.ppid()==psutil.Process().pid,
                     "Observer identity changed")
            required(proc.nice()==psutil.ABOVE_NORMAL_PRIORITY_CLASS,"Unexpected scheduling class")
            seen.append(dict(pid=child.pid,appPid=int(args[2]),scheduling="ABOVE_NORMAL"))
            return child
        except Exception:
            # Only finish the exact subprocess created by this call.
            child.communicate(timeout=10)
            raise


if __name__=="__main__":
    job["quiet"]()
    # The observer function is identical down to its bytecode. Only its
    # local launcher is different. No process-wide or system settings.
    capture=types.FunctionType(original.__code__,dict(original.__globals__,subprocess=Observer),
                               original.__name__,original.__defaults__,original.__closure__)
    required(capture.__code__ is original.__code__,"Changed observer logic")
    api["trial"].__globals__["trace_desktop"]=capture
    api["main"].__globals__["trial"]=job["isolated_trial"]
    try:
        api["main"]()
        required(len(job["order"])==18,"Incomplete launch schedule")
    finally:
        if (base/"results.json").exists():
            data={"wrapper":api["sha"](Path(__file__)),"observer":api["sha"](sampler),
                  "scope":"Only the independent DXGI observer; no measured process priority changes.",
                  "verified":seen}
            with (base/"observer.json").open("x",encoding="utf8") as f:
                json.dump(data,f,indent=2)
                f.write("\n")
