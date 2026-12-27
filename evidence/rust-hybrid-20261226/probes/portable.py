"""Exercise the extracted, unsigned production pair without QA flags."""
import ctypes as C
from ctypes import wintypes as W
import hashlib
import json
import os
from pathlib import Path
import runpy
import subprocess
import sys
import time
from zipfile import ZipFile

import psutil

EV=Path(__file__).resolve().parents[1]
ROOT=EV.parents[1]
qa=runpy.run_path(str(ROOT/"scripts/qa-native-rust.py"))
USER,owner,windows,require,sha,applications,listeners,wait=[qa[k] for k in
    ("USER","owner","windows","require","sha","applications","listeners","wait")]
USER.GetWindowTextW.argtypes=[W.HWND,W.LPWSTR,C.c_int]
USER.IsWindow.argtypes=[W.HWND]
tag=sys.argv[1]
out=(EV/sys.argv[2]).resolve()
require(out.parent==EV and not out.exists(),"Use a new evidence directory")
receipt=json.loads((EV/(tag+"-delivery.json")).read_text(encoding="utf8"))
archive=ROOT/receipt["output"]
require(sha(archive)==receipt["archive"] and archive.parent==ROOT/"dist","Archive identity")
temp=out/"temp"
temp.mkdir(parents=True)
home=temp/("samewave-island-"+tag)
with ZipFile(archive) as z:
    for entry in z.namelist():
        f=(temp/entry).resolve()
        require(f.parent==home or f.parent==home/"licenses","Unexpected member")
        require(f.relative_to(home).as_posix() in receipt["files"],"Unknown archived file")
        z.extract(entry,temp)
for name,digest in receipt["files"].items():
    require(sha(home/name)==digest,"Archive content changed")
exe=home/"samewave-island.exe"
helper=home/"samewave-business.exe"
port=17329
require(not applications() and not listeners(port),"Existing application or listener")
state=dict(status="RED",flags=[],island=sha(exe),business=sha(helper),archive=sha(archive),
    script=sha(Path(__file__)),checks=[],port=port)
env=dict(os.environ,APPDATA=str(temp/"prefs"),LOCALAPPDATA=str(temp/"local"),TEMP=str(temp),TMP=str(temp),
         ISLAND_DEMO_PORT=str(port),ISLAND_DEMO_URL=f"ws://127.0.0.1:{port}/events")
for folder in ["prefs","local"]:
    (temp/folder).mkdir()


def quiet():
    start=time.monotonic()
    while True:
        info=(W.DWORD*2)(8,0)
        require(USER.GetLastInputInfo(C.byref(info)),"Last input unavailable")
        if qa["desktop_ready"]() and ((C.windll.kernel32.GetTickCount()-info[1])&0xffffffff)>=60000:
            return int(info[1])
        require(time.monotonic()-start<1200 and not (out/"STOP").exists(),"Desktop busy")
        time.sleep(1)


def verified(p,where,parent,created):
    return p.is_running() and p.ppid()==parent and p.create_time()==created and Path(p.exe())==where


def title(h):
    buffer=C.create_unicode_buffer(80)
    USER.GetWindowTextW(h,buffer,80)
    return buffer.value


def wait_for_view(p,word):
    return wait("Visible "+word,lambda:next((h for h in windows(p.pid) if
        USER.IsWindowVisible(h) and owner(h)==p.pid and word in title(h)),None),12)


def issue(cmd):
    require(qa["desktop_ready"]() and verified(p,exe,os.getpid(),created)
            and owner(island)==p.pid and USER.PostMessageW(island,0x111,cmd,0),"Owned app menu route")


quiet()
require(not applications() and not listeners(port),"Lost launch exclusivity")
foreground=USER.GetForegroundWindow()
island=None
child=None
p=psutil.Popen([str(exe)],cwd=home,env=env)
created=p.create_time()
state.update(pid=p.pid,created=created,parent=p.ppid())
try:
    island=wait("Native production HWND",lambda:USER.FindWindowW("Samewave.NativeIsland","Samewave Island"))
    require(owner(island)==p.pid and verified(p,exe,os.getpid(),created),"Island ownership")
    wait("Visible production island",lambda:USER.IsWindowVisible(island))
    time.sleep(.65)
    style=USER.GetWindowLongW(island,-20)&0xffffffff
    require(style&0x08280088==0x08080088 and not p.children(recursive=True),"CPU resident only")
    require(not USER.GetPropW(island,"Samewave.QA.Renderer") and not USER.GetPropW(island,"Samewave.QA.Motion"),
            "Production QA markers")
    state.update(hwnd=island,exStyle=hex(style))
    state["checks"].append("No flags, CPU layered island, no helper, no diagnostic scalars")
    issue(7)
    child=wait("One business child",lambda:next(iter(p.children()),None))
    child_created=child.create_time()
    require(verified(child,helper,p.pid,child_created) and sha(Path(child.exe()))==state["business"],
            "Helper is not from the extracted distribution")
    a=wait_for_view(child,"AI 问答")
    issue(8)
    b=wait_for_view(child,"检验报告")
    require(a!=b and len(p.children(recursive=True))==1 and not USER.GetPropW(a,"Samewave.Tool.Kind")
            and not USER.GetPropW(b,"Samewave.Tool.Kind"),"Unexpected production views")
    require(not listeners(port) and owner(island)==p.pid,"Unexpected simulator or changed HWND")
    issue(7)
    require(wait_for_view(child,"AI 问答")==a,"Duplicate route")
    state.update(child=child.pid,childCreated=child_created,question=a,reports=b)
    state["checks"].append("Two menu actions, one same-folder host, repeated route, no simulator or QA markers")
    require(owner(b)==child.pid and USER.PostMessageW(b,0x10,0,0),"Close reports")
    wait("Close one view",lambda:not USER.IsWindow(b))
    require(USER.IsWindow(a) and owner(a)==child.pid,"Lost unrelated view")
    state["checks"].append("Independent views, exit with one view open")
    state["status"]="PASS"
except Exception as error:
    state["failure"]=str(error)
    raise
finally:
    active=USER.GetForegroundWindow()
    restore=bool(active and owner(active) in [p.pid,child.pid if child else 0])
    if verified(p,exe,os.getpid(),created):
        if island and owner(island)==p.pid:
            USER.PostMessageW(island,0x10,0,0)
        else:
            state["status"]="RED"
            p.terminate()
        state["exit"]=p.wait(timeout=12)
    if child:
        child.wait(timeout=7)
    if restore and foreground:
        USER.SetForegroundWindow(foreground)
    state["remainingApps"]=applications()
    state["listeners"]=list(listeners(port))
    if state.get("exit")!=0 or state["remainingApps"] or state["listeners"]:
        state["status"]="RED"
    (out/"results.json").write_text(json.dumps(state,indent=2),encoding="utf8")
    print(state)
require(state["status"]=="PASS","Production launch failed")
