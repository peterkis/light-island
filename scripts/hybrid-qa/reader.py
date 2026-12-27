"""Test only the owned, loopback fixture. No connection to hospital systems."""
import os
from pathlib import Path
from queue import Queue, Empty
import subprocess
from threading import Thread

import psutil

from desktop import (ASK, REPORTS, USER, W, C, ROOT, diag, listeners, require, sha, clock)

SCRIPT = Path(__file__).with_name("source.mjs")


class Source:
    def __init__(self, probe):
        self.probe = probe
        self.events = Queue()

    def __enter__(self):
        import json
        require(not listeners(self.probe.port), "Port already in use")
        self.proc = psutil.Popen(["node", str(SCRIPT), str(self.probe.port)],cwd=ROOT,
            creationflags=subprocess.CREATE_NO_WINDOW, stdin=subprocess.PIPE,stdout=subprocess.PIPE,
            encoding="utf-8")
        self.created = self.proc.create_time()
        self.probe.report["fixture"] = {"sha256":sha(SCRIPT),"pid":self.proc.pid,"created":self.created}

        def output():
            for line in self.proc.stdout:
                self.events.put(json.loads(line)["event"])
        Thread(target=output,daemon=True).start()
        try:
            self.expect("listening")
            require(listeners(self.probe.port)=={self.proc.pid}, "Listener ownership mismatch")
        except Exception:
            self.__exit__()
            raise
        return self

    def expect(self, name, seconds=10):
        require(self.proc.poll() is None, "Synthetic fixture exited")
        try:
            event=self.events.get(timeout=seconds)
        except Empty:
            raise TimeoutError("Waiting for "+name+" from fixture") from None
        require(event==name, f"Expected {name}, received {event}")

    def emit(self, command):
        require(self.proc.poll() is None and self.proc.ppid()==os.getpid() and
                self.proc.create_time()==self.created, "Lost synthetic source")
        start=clock()
        self.proc.stdin.write(command+"\n")
        self.proc.stdin.flush()
        self.expect(command)
        return start

    def __exit__(self, *_):
        if self.proc.poll() is None and self.proc.create_time()==self.created and self.proc.ppid()==os.getpid():
            self.proc.stdin.close()
            try:
                self.proc.wait(timeout=5)
            except subprocess.TimeoutExpired:
                self.proc.terminate()
                self.proc.wait(timeout=5)
                raise
        self.probe.report["fixture"]["exitCode"]=self.proc.returncode
        require(self.proc.returncode==0 and not listeners(self.probe.port),"Fixture shutdown")


def workbench(p):
    """Use the shipped workbench as well as the controllable delay fixture."""
    p.launch("--business-idle-ms=900")
    p.launch_service()
    p.connected()
    p.await_("independent preview",lambda:any(c["role"]=="preview" for c in p.request()["clients"]),30,interval=.25)
    if USER.GetForegroundWindow()!=p.plate:
        p.focus_witness(after_workbench=True)
    p.send("personal",command="start",duration=300000)
    deadline=p.deadline()
    a=p.show(ASK)
    p.type(a,"计时器")
    p.send("scenario",scenario="S04",labVariant="baseline")
    p.send("view",mode="open",scenario="S04")
    p.await_qa("Report",3)
    p.foreground(a)
    h=p.show(REPORTS)
    p.expect(h,"Source",3)
    p.expect(h,"Rows",1)
    p.key(h,13)
    p.expect(h,"Items",8)
    active=p.request()["clients"]
    require(sum(c["role"]=="island" for c in active)==1 and any(c["role"]=="preview" for c in active),
            "Tool windows must not create separate source clients")
    require(p.qa("Report")==3 and deadline==p.deadline(),"Two readers changed one another")
    p.passed("same shipped workbench, separate primary and search reads, single desktop source client",
             clients=len(active), protected=diag(h,"Protected"), items=diag(h,"Items"))
    p.show(ASK)
    p.expect(h,"Masked",1)
    p.expect(h,"Items",0)
    p.send("configure",settings={"privacy":True})
    p.gone(h,REPORTS)
    p.await_qa("Report",1)
    p.await_qa("Lab",1)
    p.foreground(a)
    require(diag(a,"Input")==3 and p.deadline()==deadline,"Loss of authority moved focus, reset timer or draft")
    p.passed("both real readers cleared on workbench privacy, unrelated draft intact")
    p.stop("workbench")
    p.await_qa("Online",2)
    require(p.deadline()==deadline and diag(a,"Input")==3,"Workbench shutdown reset independent state")
    p.close(a)
    p.retired()
    p.stop("island")


def readers(p,software=False):
    backend=2 if software else 1
    p.launch("--business-idle-ms=1000",*(["--business-renderer=cpu"] if software else []))
    with Source(p) as source:
        source.expect("online",30)
        p.await_qa("Online",1)
        source.emit("timer")
        deadline=p.deadline()
        a=p.show(ASK,backend)
        p.type(a,"合成")
        source.emit("lock")
        p.retired()
        p.await_qa("BusinessState",9)
        source.emit("publish")
        p.await_qa("BusinessState",1)
        require(not p.qa("BusinessPid") and p.deadline()==deadline, "Restore must not initialize the host")
        a=p.show(ASK,backend)
        p.expect(a,"Input",0)
        p.passed("source lock drops personal draft and clears blocked tray status on restoration")
        p.type(a,"工具")
        pid=p.helper().pid

        def current():
            nonlocal pid
            h=p.show(REPORTS,backend)
            p.expect(h,"Source",3)
            p.expect(h,"Rows",1)
            p.expect(h,"Items",0)
            p.expect(h,"Protected",1)
            policy=W.DWORD()
            require(USER.GetWindowDisplayAffinity(h,C.byref(policy)) and policy.value in (1,17),"Display protection not applied")
            require(p.helper().pid==pid and p.qa("Report")==1,"Wrong host or other reader acquired a report")
            return h

        def read(h):
            p.key(h,13)
            source.expect("read")
            p.expect(h,"Loading",1)
            p.await_qa("BusinessPending",1)

        def loaded(h):
            read(h)
            source.emit("reply")
            p.expect(h,"Items",8)
            p.await_qa("BusinessPending",0)
            p.expect(h,"Loading",0)
            require(diag(h,"Expiry")>0,"Missing read expiry")

        h=current()
        read(h)
        p.key(h,27)
        p.await_qa("BusinessPending",0)
        p.expect(h,"Loading",0)
        read(h)
        source.emit("reply")
        p.settle(.18)
        require(diag(h,"Loading") and not diag(h,"Items"),"First request restored a discarded session")
        source.emit("mismatch")
        p.expect(h,"Loading",0)
        p.expect(h,"Items",0)
        p.passed("cancel, wrong revision and correlated late reply")
        read(h)
        p.close(h)
        p.await_qa("BusinessPending",0)
        h=current()
        source.emit("reply")
        p.settle(.15)
        require(not diag(h,"Items") and not diag(h,"Selection"),"Closed window revived from late reply")
        p.passed("closed reading cannot cross a fresh window")
        read(h)
        p.expect(h,"Loading",0,8)
        p.await_qa("BusinessPending",0)
        source.emit("reply")
        p.settle(.15)
        p.expect(h,"Items",0)
        p.passed("timed out read cannot resume")
        for event in ("delete","revision","withdraw","privacy","role","notice","disconnect"):
            if event=="revision":
                read(h)
            else:
                loaded(h)
                expiry=diag(h,"Expiry")
                require(p.show(REPORTS,backend)==h and diag(h,"Expiry")==expiry,"Wake renewed reading")
            # A notification and source changes must leave the independent
            # question editor alone. Only the report HWND may disappear.
            require(p.show(ASK,backend)==a,"Unexpected AI replacement")
            p.expect(h,"Masked",1)
            p.expect(h,"Items",0)
            start=source.emit(event)
            p.gone(h,REPORTS)
            elapsed=round((clock()-start)*1000,2)
            p.await_qa("BusinessPending",0)
            p.foreground(a)
            require(p.helper().pid==pid and diag(a,"Input")==2 and p.deadline()==deadline,
                    "Reader leaked into AI, moved focus or changed personal deadline")
            require(p.qa("Report")==1,"Island got the tool's private answer")
            p.passed("retired report on "+event,observedCloseMs=elapsed,helper=pid,deadlineUnchanged=True)
            if event=="disconnect":
                break
            if event=="delete":
                empty=p.show(REPORTS,backend)
                p.expect(empty,"Source",3)
                p.expect(empty,"Rows",0)
                p.key(empty,13)
                p.expect(empty,"Items",0)
                p.expect(empty,"Loading",0)
                p.close(empty)
                p.passed("empty online catalog stays empty after reopening and Enter")
            if event=="revision":
                source.emit("reply")
            source.emit("publish")
            p.settle(.12)
            h=current()
    p.await_qa("Online",2)
    h=p.show(REPORTS,backend)
    p.expect(h,"Source",4)
    p.expect(h,"Rows",0)
    p.expect(h,"Items",0)
    p.close(h)
    p.close(a)
    p.retired()
    require(p.deadline()==deadline,"Disconnect changed timer")
    p.stop("island")
