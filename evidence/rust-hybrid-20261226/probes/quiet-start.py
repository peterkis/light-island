"""Wait for a verified quiet, interactive session before a bounded owned desktop run."""
import argparse
import ctypes as C
from ctypes import wintypes as W
from pathlib import Path
import runpy
import sys
import time

EV=Path(__file__).resolve().parents[1]
ROOT=EV.parents[1]
scripts=ROOT/"scripts"
previous=EV.parent/"rust-island-gpu-20261226/probes"
sys.path.insert(0,str(scripts))
qa=runpy.run_path(str(scripts/"qa-native-rust.py"))
parser=argparse.ArgumentParser()
parser.add_argument("mode",choices=["default","gpu","drag-cpu","drag-gpu","drag-host-loss","drag-pill-loss","paths","still"])
parser.add_argument("tag")
args=parser.parse_args()
location=(EV/args.tag).resolve()
if location.parent!=EV or location.exists():
    raise ValueError("Use a new child directory")
if args.mode in ("default","gpu"):
    file=scripts/"qa-native-rust.py"
    flags=["--renderer",args.mode,"--output",str(location)]
elif args.mode=="paths":
    file=previous/"backends.py"
    flags=[str(location)]
elif args.mode=="still":
    file=previous/"stills.py"
    flags=[str(location)]
else:
    file=Path(__file__).with_name("tether_native.py")
    flags=[str(location),"--renderer",args.mode[5:]]
start=time.monotonic()
while True:
    info=(W.DWORD*2)(8,0)
    if not qa["USER"].GetLastInputInfo(C.byref(info)):
        raise RuntimeError("Unknown last-input state")
    if ((C.windll.kernel32.GetTickCount()-info[1]) & 0xffffffff)>=60000 and qa["desktop_ready"]():
        break
    if time.monotonic()-start>=1200 or (EV/"STOP").exists():
        raise RuntimeError("Desktop stayed busy or operator stopped QA")
    time.sleep(1)
if qa["applications"]():
    raise RuntimeError("Another app is running")
print("Start",args.mode,"driver",qa["sha"](file),"after",round(time.monotonic()-start,1),
      "seconds. Input desktop active and idle.",flush=True)
sys.argv=[str(file),*flags]
runpy.run_path(str(file),run_name="__main__")
