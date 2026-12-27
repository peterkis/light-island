# /// script
# requires-python = ">=3.11"
# dependencies = ["pillow>=10", "psutil>=6"]
# ///
"""Finite, owned Win32 test. Use the existing synthetic witness and an idle desktop."""
import argparse
from contextlib import contextmanager
import ctypes as C
from ctypes import wintypes as W
from pathlib import Path
import os
import runpy
import time

ROOT=Path(__file__).resolve().parents[3]
qa=runpy.run_path(str(ROOT/"scripts/qa-native-rust.py"))
Run, Witness, USER, wait, require, applications, listeners, rect, sha, hit, owner, cursor = (
    qa[k] for k in ("Run","Witness","USER","wait","require","applications","listeners","rect","sha","hit","owner","cursor"))
Input,Payload,Mouse=(qa[k] for k in ("Input","Payload","Mouse"))
PILL="Samewave.NativePill"


class GuiThread(C.Structure):
    _fields_=[("cbSize",W.DWORD),("flags",W.DWORD),("active",W.HWND),("focus",W.HWND),
              ("capture",W.HWND),("menu",W.HWND),("move",W.HWND),("caret",W.HWND),("area",W.RECT)]


def captured(h):
    tid=USER.GetWindowThreadProcessId(h,None)
    info=GuiThread()
    info.cbSize=C.sizeof(info)
    require(tid and USER.GetGUIThreadInfo(tid,C.byref(info)), "No GUI thread")
    return info.capture==h


class Drag(Witness):
    def point(self,dx,dy):
        return self.x+round(dx*self.s), round(dy*self.s)

    def on(self, dx, dy, target):
        return hit(*self.point(dx,dy))==target

    def check(self):
        require(cursor()==self.last,"User moved pointer")
        require(rect(self.h)==self.baseline and owner(self.h)==self.run.verify("island").pid,
                "Island HWND or ownership changed")
        require(self.run.qa("Lab")==1,"Unexpected reader")

    def button(self, flags):
        event=Input(0,Payload(mouse=Mouse(flags=flags)))
        require(USER.SendInput(1,C.byref(event),C.sizeof(Input))==1,"Unbalanced mouse input")

    @contextmanager
    def grab(self, dx, dy, target):
        self.pointer(dx,dy,target,lead_ms=45)
        self.check()
        require(self.on(dx,dy,target) and owner(target)==owner(self.h),"Unexpected press target")
        require(not any(USER.GetAsyncKeyState(k)<0 for k in (1,2,4,16,17,18,91,92)),"User input active")
        self.button(2)
        try:
            wait("The main island did not capture the press",lambda:captured(self.h),2)
            require(USER.GetForegroundWindow()==self.h,"Click did not focus main island")
            yield
            self.check()
            require(captured(self.h),"Capture escaped")
        finally:
            # Always balance our own button transition, including a cancelled run.
            self.button(4)
        self.settle(50)
        wait("Button still captured",lambda:not captured(self.h),3)

    def move(self, dx, dy, duration=280):
        start=self.last
        end=self.point(dx,dy)
        steps=max(3,round(duration/18))
        for i in range(1,steps+1):
            next_point=tuple(round(a+(b-a)*i/steps) for a,b in zip(start,end))
            require(self.last==cursor() and captured(self.h) and USER.GetForegroundWindow()==self.h,
                    "Drag interrupted")
            surface=hit(*next_point)
            require(surface==self.plate or (surface and owner(surface)==owner(self.h)),
                    "Drag path leaves synthetic witness")
            require(USER.SetCursorPos(*next_point),"Movement refused")
            self.last=next_point
            self.settle(16)

    def child(self,visible=True):
        h=USER.FindWindowW(PILL,None)
        if not h:
            return None
        require(owner(h)==self.run.verify("island").pid and USER.GetWindow(h,4)==self.h,
                "Capsule has wrong owner")
        if visible and not USER.IsWindowVisible(h):
            return None
        return h

    def evidence(self, name):
        self.check()
        img=self.capture(name)
        r=self.run
        r.report.setdefault("frames",[]).append(dict(
            frame=name,renderer=r.qa("Renderer"),tether=r.qa("Tether"),deadline=r.deadline(),
            box=rect(self.h),popup=rect(self.child()) if self.child() else None,
            gpui=r.qa("GpuiFrames"),popupGpui=r.qa("PillGpuiFrames"),
            sha256=sha(r.out/(name+".png"))))
        r.save()
        return img

    def exercise_drag(self):
        run=self.run
        self.root.update()
        self.plate=USER.GetAncestor(self.root.winfo_id(),2)
        require(owner(self.plate)==os.getpid(),"Not the synthetic plate")
        USER.SetForegroundWindow(self.plate)
        self.top()
        # The background might not be granted activation by the shell.
        # Establish the user focus on our own verified plate before any
        # scenario or drag and retain the original assertion below.
        require(qa["desktop_ready"](),"Inactive desktop")
        self.pointer(224,80,self.plate,click=True)
        # Clicking a TOPMOST witness raises it above the other TOPMOST
        # window. Restore the same two-layer ordering as Witness.exercise.
        # Never activate the island or cover the participant's controls.
        self.top()
        require(self.on(0,5,self.h),"Owned plate still covers island at startup")
        self.check_foreground("Foreign focus before test")
        run.send("personal",command="start",duration=300000)
        deadline=run.deadline()
        run.send("scenario",scenario="S02")
        run.send("view",mode="open",scenario="S02")
        run.await_qa("Scene",4)
        run.send("view",mode="compact")
        run.await_qa("Scene",2)
        run.await_qa("Settled",1)
        run.await_qa("Tether",2)
        self.settle(350)
        self.check_foreground("Notification took keyboard focus")
        self.evidence("01-joined")
        require(self.on(134,18,self.h) and self.on(87,18,self.h) and self.on(213,18,self.plate),
                "Expected one seamless host")
        run.passed("single joined host does not take notification focus",deadline=deadline,dpi=self.s*96)
        with self.grab(134,18,self.h):
            self.move(91,59,470)
            run.await_qa("Tether",3)
            self.settle(450)
            self.evidence("02-draw")
            self.move(88,100)
            run.await_qa("Tether",4)
            self.settle(330)
            self.evidence("03-off")
            require(self.on(88,58,self.plate),"Disconnected neck blocks input")
            self.move(147,190,370)
            wait("No owned detached HWND",self.child,5)
            self.settle(330)
        run.await_qa("Tether",5)
        self.settle(820)
        child=wait("No parked unit",self.child)
        style=USER.GetWindowLongW(child,-20)&0xffffffff
        require(style&0x08000080==0x08000080 and self.on(147,190,child),"Incorrect detached window")
        require(self.on(147,86,self.plate) and self.on(103,174,self.plate),"Detached rectangle blocks clicks")
        img=self.evidence("04-parked")
        expected={"gpu":1,"auto":1,"cpu":2,"no-device":3,"pill-loss":3,"host-loss":3}[run.renderer]
        run.await_qa("Renderer",expected)
        if expected==1 or run.renderer in ("pill-loss","host-loss"):
            require(run.qa("PillGpuiFrames")>0,"No secondary GPUI scene")
        if run.renderer in ("pill-loss","host-loss"):
            require(style&0x00080000 and USER.GetWindowLongW(self.h,-20)&0x00080000,
                    "The two live HWNDs did not both switch to CPU")
            require(run.qa("GpuFailure")==0x887A0005,"Unexpected device-loss error")
        # Detect an empty/black placeholder, with no OCR and no off-plate pixels.
        pill=img.crop(tuple(round(v*self.s) for v in (244+118,180,244+176,199))).convert("RGB")
        colors=list(pill.get_flattened_data() if hasattr(pill,"get_flattened_data") else pill.getdata())
        require(any(r>b+80 for r,g,b in colors) and any(min(r,g,b)>235 for r,g,b in colors)
                and any(max(r,g,b)<18 for r,g,b in colors),"Missing clock ink")
        run.passed("separate timer is visible, active and click-through outside the capsule",
                   popup=rect(child),style=hex(style),renderer=expected)
        with self.grab(147,190,child):
            self.move(99,91,410)
            self.settle(160)
            self.move(80,59,340)
            run.await_qa("Tether",3)
            self.settle(530)
            require(not self.child() and self.on(80,39,self.h),"Missing reconnected liquid hit surface")
            image=self.evidence("05-bridge")
            require(max(image.getpixel((round((244+80)*self.s),round(39*self.s)))[:3])<50,
                    "Input bridge was not visible on screen")
        run.await_qa("Tether",2)
        run.await_qa("Settled",1)
        self.pointer(219,90,self.plate)
        self.settle(760)
        self.evidence("06-merged")
        require(not self.child(False) and self.on(80,59,self.plate) and self.on(134,18,self.h),
                "Lost host or stale secondary surface")
        require(deadline==run.deadline(),"Drag/drop changed timer deadline")
        run.passed("second grab forwards to the same stable HWND, reconnects and merges")
        with self.grab(134,18,self.h):
            self.move(-116,190,450)
            self.settle(300)
        run.await_qa("Tether",5)
        self.settle(530)
        wait("No second park",self.child)
        self.check()
        require(USER.PostMessageW(self.h,0x111,6,0),"Return command rejected")
        run.await_qa("Tether",2)
        self.settle(250)
        require(not self.child(False) and deadline==run.deadline(),"Tray return left stale state")
        self.pointer(134,18,self.h,click=True)
        run.await_qa("Scene",4)
        run.await_qa("Settled",1)
        require(run.deadline()==deadline,"Click altered the timer")
        run.passed("second tear, tray return and click-to-open preserve deadline")


def main():
    p=argparse.ArgumentParser()
    p.add_argument("out",type=Path)
    p.add_argument("--renderer",choices=["auto","gpu","cpu","pill-loss","host-loss","no-device"],default="auto")
    p.add_argument("--liquid",action="store_true")
    args=p.parse_args()
    port=17325
    base=args.out.resolve()
    require(ROOT/"evidence" in base.parents and not base.exists(),"Use a fresh evidence folder")
    require(not applications() and not listeners(port) and not USER.FindWindowW("Samewave.NativeIsland",None)
            and not USER.FindWindowW(PILL,None),"Other app present, untouched")
    run=Run(base,port,False,args.renderer,args.liquid)
    run.report.update(capture="bounded synthetic witness",driverSHA256=sha(Path(__file__)))
    run.save()
    try:
        run.start("island")
        run.launch_service()
        run.connected()
        wait("Independent preview",lambda:any(p["role"]=="preview" for p in run.request()["clients"]),25,interval=.2)
        run.report["status"]="RED"
        with Drag(run) as screen:
            screen.exercise_drag()
        run.stop("island")
        run.stop("workbench")
        run.report["status"]="PASS"
    except Exception as error:
        run.report.update(status="RED",failure=str(error))
        raise
    finally:
        run.cleanup()
        if run.report.get("cleanupIssues") or run.report.get("remainingApps",True) or run.report.get("remainingListeners",True):
            run.report["status"]="CLEANUP_FAILURE"
        run.save()
    require(run.report["status"]=="PASS","QA failed")


if __name__=="__main__":
    main()
