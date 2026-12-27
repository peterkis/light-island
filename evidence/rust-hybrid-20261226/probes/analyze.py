"""Derive published numbers from accepted trials, never from a filtered metric."""
import argparse
import json
from hashlib import sha256
from pathlib import Path
from measurements import recalc, stats

EV=Path(__file__).resolve().parents[1]
ROOT=EV.parents[1]
ARGS=argparse.ArgumentParser()
ARGS.add_argument("folder",type=Path)
ARGS.add_argument("common",type=Path)
ARGS.add_argument("gpu_latency",type=Path)
ARGS.add_argument("cpu_latency",type=Path)
ARGS.add_argument("gpu_resources",type=Path)
ARGS.add_argument("cpu_resources",type=Path)
args=ARGS.parse_args()
out=args.folder.resolve()
assert EV in out.parents and not out.exists()
hashes={}

def read(file):
    file=file.resolve()
    assert EV in file.parents
    data=file.read_bytes()
    hashes[file.relative_to(EV).as_posix()]=sha256(data).hexdigest()
    return json.loads(data)

def results(folder):
    value=read(folder/"results.json")
    assert value["status"]=="PASS" and not value["smoke"]
    assert not value["remainingApps"] and not value["remainingListeners"]
    return value

common=results(args.common)
quiet=read(args.common/"quiet.json")
observer=read(args.common/"observer.json")
ambient=read(args.common/"ambient.json")
assert ambient["measurements"]==hashes[(args.common.resolve()/"results.json").relative_to(EV).as_posix()]
order=["original","cpu","hybrid","gpu","cpu","gpu","original","hybrid",
       "gpu","hybrid","cpu","original","hybrid","original","gpu","cpu"]
assert quiet["accepted"]==order==common["trialOrder"]==[t["client"] for t in common["trials"]]
accepted=[x for x in quiet["attempts"] if x["decision"]=="accepted"]
assert len(accepted)==16 and all(not x["inputChanged"] and not x["pointerChanged"] for x in accepted)
assert observer["observer"]==common["observerSHA256"]
assert all(o["scheduling"]=="ABOVE_NORMAL" for o in observer["verified"])
modes=["original","cpu","gpu","hybrid"]
durations={"idle":6.,"openClose":8.1,"countdown":6.}
backend={"cpu":2,"gpu":1,"hybrid":2}
trials=common["trials"]
assert all(len({t[k] for t in trials})==1 for k in ["dpi","observerSHA256"])
ncpu=common["logicalCPUs"]
client_hashes={}
summary={}
for name in modes:
    chosen=[t for t in trials if t["client"]==name]
    assert len(chosen)==4 and len({t["sha256"] for t in chosen})==1
    client_hashes[name]=chosen[0]["sha256"]
    phases={p:[] for p in durations}
    for t in chosen:
        assert t["cleanupPassed"] and t["status"]=="PASS" and t["exitCode"]==0 and not t["survivors"]
        assert t["motion"]["mode"]=="full"
        if name=="original":
            assert t["flags"]==["--qa-cdp"] and t["webViewRuntime"]
        else:
            flags=["--qa-native"]+([] if name=="hybrid" else ["--renderer="+name])
            assert t["flags"]==flags and t["renderer"]==backend[name]
            assert (t["presented"]>0)==(name=="gpu")
        assert len(t["desktop"])==4 and len(t["traces"])==6
        assert sum(o["appPid"]==t["pid"] for o in observer["verified"])>=4
        for key,target in durations.items():
            item=t["phases"][key]
            row=recalc(item,ncpu)
            assert row["samples"]>=20 and abs(row["seconds"]-target)<.5
            assert name=="original" or row["processes"]==1
            phases[key].append(row)
    desktop=[s for t in chosen for s in t["desktop"]]
    hrgn=[s for t in chosen for s in t["traces"]]
    summary[name]=dict(bootMs=stats(t["firstRegionMs"] for t in chosen),
        firstVisibleMs=stats(f["firstChangedMs"] for f in desktop),
        firstRegionMs=stats(f["firstChangedMs"] for f in hrgn),
        intervalsMs=stats(v for f in desktop for v in f["intervalMs"]),
        changes=stats(f["first500msCount"] for f in desktop),
        merged=sum(f["mergedUpdates"] for f in desktop),
        churn=sum(p["churn"] for t in chosen for p in t["phases"].values()),
        phases={k:{v:stats(r[v] for r in group) for v in group[0]} for k,group in phases.items()})
assert client_hashes["cpu"]==client_hashes["gpu"] and client_hashes["hybrid"]!=client_hashes["cpu"]
assert len({t["webViewRuntime"] for t in trials if t["client"]=="original"})==1
helper={}
helper_sha=set()
for mode,code in (("gpu",1),("cpu",2)):
    values=results(getattr(args,mode+"_latency"))
    resource=results(getattr(args,mode+"_resources"))
    for run in [values,resource]:
        assert run["expectedBusinessBackend"]==mode
        assert len(run["launches"])==1 and run["launches"][0]["sha256"]==client_hashes["hybrid"]
        assert run["launches"][0]["exitCode"]==0
        helper_sha.add(run["businessSHA256"])
        assert run["displayPx"]==common["display"] and run["windows"]==common["windows"]
    assert len(values["helpers"])==20 and len(resource["helpers"])==1
    assert all(x["renderer"]==code for x in values["latency"])
    latency={}
    for phase in ["cold","warm","sibling","reuse"]:
        latency[phase]={}
        for key in ["ask","reports","both"]:
            samples=[x for x in values["latency"] if x["phase"]==phase and (key=="both" or x["tool"]==key)]
            # 20 cold cycles alternate which tool is first. Both views are
            # then reused once and reopened three times apiece in every cycle.
            per_tool={"cold":10,"sibling":10,"reuse":20,"warm":60}
            assert len(samples)==per_tool[phase]*(2 if key=="both" else 1)
            d=latency[phase][key]={}
            for field in ["committedMs","focusedMs"]:
                d[field]=stats(x[field] for x in samples)
                if key!="both":
                    assert d[field]["p95"]==values["summary"][phase][key][field]["p95"]
    phases={}
    for key,phase in resource["resources"].items():
        assert not phase["churn"] and phase["islandBackend"]==2
        assert phase["maxProcesses"]==(1 if key in ["resident","afterExit"] else 2)
        phases[key]=recalc(phase,ncpu)
    scroll=resource["resources"]["scrollBoth"]
    helper[mode]=dict(latency=latency,phases=phases,scrollRows=scroll["last"]-scroll["first"],
        retiredSeconds=resource["retiredAfterSeconds"],stream=resource["resources"]["stream"]["checkpoints"])
assert len(helper_sha)==1
totals=dict(common=summary,helper=helper,executables={**client_hashes,"helper":next(iter(helper_sha))},
            machine=dict(logical=ncpu,physical=common["physicalCPUs"],windows=common["windows"],display=common["display"],
            dpi=trials[0]["dpi"],webview=next(t["webViewRuntime"] for t in trials if t["client"]=="original"),
            ambientCpu=stats(x["systemPct"] for x in ambient["samples"]),
            availableMiB=stats(x["availableMiB"] for x in ambient["samples"])),
            checks=dict(tests=len(trials),resourceWindows=len(trials)*3,excluded=len(quiet["attempts"])-16,
            hrgn=sum(len(t["traces"]) for t in trials),desktop=sum(len(t["desktop"]) for t in trials),
            resourceSamples=sum(len(p["samples"]) for t in trials for p in t["phases"].values())),
            sourceSHA256=hashes)
out.mkdir(parents=True)
(out/"summary.json").write_text(json.dumps(totals,ensure_ascii=False,indent=2)+"\n",encoding="utf8")
template=(EV/"probes/dashboard.html").read_text(encoding="utf8")
(out/"comparison.html").write_text(template.replace("%DATA%",json.dumps(totals,ensure_ascii=True)),encoding="utf8")
print(json.dumps(totals["checks"]))
for client,v in summary.items():
    print(client,"idle-private",v["phases"]["idle"]["private"]["median"],
          "open CPU",v["phases"]["openClose"]["cpuMachine"]["median"])
for client,v in helper.items():
    print(client,{k:r["both"]["committedMs"]["p95"] for k,r in v["latency"].items()})
