"""Two separate workloads: input latency without PDH, then tree resources with PDH."""
import math
from statistics import median

from island_gpu_counters import GpuCounters
from desktop import (ASK, REPORTS, KINDS, USER, performance, require, diag, clock)


def stats(samples):
    s=sorted(samples)
    return dict(n=len(s),min=s[0],median=round(median(s),3),p95=s[math.ceil(.95*len(s))-1],max=s[-1])


def latency(p, renderer, smoke):
    quick=1 if smoke else 10
    repeat=1 if smoke else 3
    p.launch("--business-idle-ms=1200","--business-renderer="+("cpu" if renderer==2 else "auto"))
    for i in range(quick*2):
        first=ASK if i%2==0 else REPORTS
        other=3-first
        h=p.wake_to_input(first,"cold",renderer)
        pid=p.helper().pid
        # Distinguish an existing view activation, the first sibling window,
        # and re-opening with a resident graphics runtime and no other view.
        b=p.wake_to_input(other,"sibling",renderer)
        require(p.helper().pid==pid and p.qa("BusinessWindows")==3 and diag(h,"Input")==1,
                "Two independent views expected")
        for to,handle in [(first,h),(other,b)]:
            # A pre-existing query must survive. A new character is the proof
            # of input, not simply regaining an HWND.
            before=p.qa("BusinessStarts")
            start=p.hotkey(to)
            active=p.wait_tool(to)
            focused=clock()
            require(active==handle and diag(active,"Input")==1,"Activation replaced a window")
            from desktop import Input, unicode_keys, C, cursor, owner
            payload=(Input*2)(*unicode_keys("频"))
            require(owner(active)==pid and USER.GetForegroundWindow()==active and cursor()==p.last,
                    "Lost verified target")
            require(USER.SendInput(2,payload,C.sizeof(Input))==2,"Typed input failed")
            p.await_("reuse typed character",lambda:diag(active,"Input")==2,interval=.001)
            end=clock()
            require(before==p.qa("BusinessStarts") and p.check_tool(active).pid==pid,"Unexpected warm start")
            p.report["latency"].append(dict(tool=KINDS[to],phase="reuse",pid=pid,hwnd=handle,
                renderer=renderer,generation=diag(active,"Window"),focusedMs=round((focused-start)*1000,3),
                committedMs=round((end-start)*1000,3)))
        p.close(b)
        p.close(h)
        for _ in range(repeat):
            for tool in [other,first]:
                p.settle(.12)
                h=p.wake_to_input(tool,"warm",renderer)
                require(p.helper().pid==pid and diag(h,"Input")==1,"Warm state leaked")
                p.close(h)
        p.retired()
        p.save()
    p.stop("island")
    result={}
    for phase in ["cold","warm","sibling","reuse"]:
        result[phase]={}
        for label in KINDS.values():
            subset=[m for m in p.report["latency"] if m["phase"]==phase and m["tool"]==label]
            result[phase][label]={k:stats([m[k] for m in subset]) for k in ["committedMs","focusedMs"]}
    p.report["summary"]=result
    p.passed("cold, warm, sibling and existing window to first committed character",
             n=len(p.report["latency"]),renderer=renderer,smoke=smoke)


def resources(p,renderer,smoke):
    p.launch("--business-idle-ms=3500" if smoke else "--business-idle-ms=30000",
             "--business-renderer="+("cpu" if renderer==2 else "auto"))
    resources=p.report["resources"]
    parent=p.verify("island")
    counters=GpuCounters()

    def sample(name,*,actions=None,duration=None,expected=2):
        span=duration or (1.0 if smoke else 5.)
        snapshot=performance["record_resources"](parent,span,actions,counters)
        resources[name]=snapshot
        require(snapshot["maxProcesses"]==expected and not snapshot["churn"],"Process change in "+name)
        snapshot["hostPid"]=p.qa("BusinessPid")
        snapshot["islandBackend"]=p.qa("Renderer")
        snapshot["windowsMask"]=p.qa("BusinessWindows")
        require(snapshot["islandBackend"]==2 and not p.qa("GpuFrames"),"Island switched renderer")
        print(name,round(snapshot["metrics"]["tree"]["privateMiB"]["mean"],2),"MiB",flush=True)
        p.save()

    try:
        p.settle(1.)
        sample("resident",expected=1)
        a=p.show(ASK,renderer)
        helper=p.helper()
        p.settle(.8)
        sample("questionIdle")
        p.type(a,"如何拖出计时器以及暂停和恢复计时")
        # The key and end time of the stream are captured independently of
        # the fixed-duration resource sample. Counts must advance in-window.
        sequence=[]
        def stream():
            p.key(a,13)
            p.expect(a,"Phase",2)
        def count():
            sequence.append((diag(a,"Phase"),diag(a,"Output")))
        sample("stream",actions=[(0.,stream),*[(i*.15,count) for i in range(1,21)]],duration=3.3)
        p.expect(a,"Phase",3,10)
        require(len({n for stage,n in sequence if stage==2})>2,"Did not observe a stream")
        resources["stream"]["checkpoints"]=sequence
        p.close(a)
        h=p.show(REPORTS,renderer)
        p.expect(h,"Rows",1200)
        p.settle(.8)
        sample("reportsIdle")
        a=p.show(ASK,renderer)
        h=p.show(REPORTS,renderer)
        p.expect(h,"Rows",1200)
        require(p.helper().pid==helper.pid and p.qa("BusinessStarts")==1,"Lost shared host")
        p.settle(.8)
        sample("bothIdle")
        p.position(h,120,264)
        def row():
            if renderer==2:
                return 1+USER.SendMessageW(USER.GetDlgItem(h,8),0x18e,0,0)
            return diag(h,"ListFirst")
        first=row()
        n=20 if smoke else 100
        points=[]
        def scroll():
            points.append(row())
            p.wheel(h)
        sample("scrollBoth",actions=[(i*.05,scroll) for i in range(n)],duration=n*.05+.2)
        p.settle(.3)
        last=row()
        require(last>first+5 and len(set(points))>4,"List did not physically scroll")
        resources["scrollBoth"].update(first=first,last=last,observed=points)
        p.close(h)
        p.close(a)
        closed=clock()
        p.settle(.4)
        sample("warmWithoutWindows")
        p.retired(32.)
        p.report["retiredAfterSeconds"]=round(clock()-closed,3)
        require(p.report["retiredAfterSeconds"]>=(3.35 if smoke else 29.8),"Early runtime exit")
        p.settle(.35)
        sample("afterExit",expected=1)
        if renderer==1:
            require(resources["scrollBoth"]["gpu"]["samplesWithEngines"]>0,
                    "No process-tree WDDM samples during scroll")
        p.passed("one island, one shared host, measured helpers gone on idle",backend=renderer)
        p.stop("island")
    finally:
        counters.close()
