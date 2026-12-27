"""Pool two complete measurement blocks using raw time samples, not P95s."""
from hashlib import sha256
import json
import statistics
from pathlib import Path
import sys

from measurements import recalc, stats

ev=Path(__file__).resolve().parents[1]
runs=sys.argv[1:3]
out=ev/sys.argv[3]
assert len(set(runs))==2 and out.resolve().parent==ev and not out.exists()
hashes={}
timepoints=[]
samples=[]
latencies={"gpu":[],"cpu":[]}
groups={"gpu":[],"cpu":[]}
trials=[]
checks={}
versions=[]
fixed=None
for run in runs:
    summary=ev/run/"summary.json"
    values=json.loads(summary.read_text(encoding="utf8"))
    assert values["checks"]["tests"]==16 and values["checks"]["resourceWindows"]==48
    machine={k:v for k,v in values["machine"].items() if k not in ("ambientCpu","availableMiB")}
    key=(machine,values["executables"])
    if fixed is not None:
        assert key==fixed, "Unmatched machine or application builds"
    fixed=key
    for k,v in values["checks"].items():
        checks[k]=checks.get(k,0)+v
    versions.append({"directory":run,"sha256":sha256(summary.read_bytes()).hexdigest(),
                      "launches":values["checks"]["tests"]})
    for name,checksum in values["sourceSHA256"].items():
        assert name not in hashes and ev in (ev/name).resolve().parents
        raw=(ev/name).read_bytes()
        assert sha256(raw).hexdigest()==checksum,name
        hashes[name]=checksum
        data=json.loads(raw)
        if name.endswith("/ambient.json"):
            samples+=data["samples"]
        if not name.endswith("/results.json"):
            continue
        assert data["status"]=="PASS" and not data["smoke"]
        if "trials" in data:
            assert data["trialOrder"]==[t["client"] for t in data["trials"]]
            assert len(data["trials"])==16
            timepoints.append([data["started"],data["ended"]])
            trials+=data["trials"]
        else:
            mode=data["expectedBusinessBackend"]
            assert data["businessSHA256"]==values["executables"]["helper"]
            if data["suite"]=="latency":
                assert len(data["latency"])==200
                latencies[mode]+=data["latency"]
            elif data["suite"]=="resources":
                groups[mode].append(data)
            else:
                raise ValueError("Unexpected workload")
assert len(trials)==32
machine,executables=fixed
delivery=json.loads((ev/"hybrid37-delivery.json").read_text(encoding="utf8"))
assert delivery["files"]["samewave-business.exe"]==executables["helper"]
assert delivery["files"]["samewave-island.exe"]==executables["hybrid"]
machine.update(ambientCpu=stats(x["systemPct"] for x in samples),
               availableMiB=stats(x["availableMiB"] for x in samples))
merged={}
for name in ["original","cpu","gpu","hybrid"]:
    chosen=[t for t in trials if t["client"]==name]
    assert len(chosen)==8
    phases={}
    for t in chosen:
        assert t["sha256"]==executables[name]
        for key,phase in t["phases"].items():
            row=recalc(phase,machine["logical"])
            phases.setdefault(key,[]).append(row)
    desktop=[f for t in chosen for f in t["desktop"]]
    hrgn=[f for t in chosen for f in t["traces"]]
    merged[name]=dict(bootMs=stats(t["firstRegionMs"] for t in chosen),
        firstVisibleMs=stats(f["firstChangedMs"] for f in desktop),
        firstRegionMs=stats(f["firstChangedMs"] for f in hrgn),
        intervalsMs=stats(v for f in desktop for v in f["intervalMs"]),
        changes=stats(f["first500msCount"] for f in desktop),
        merged=sum(f["mergedUpdates"] for f in desktop),
        churn=sum(p["churn"] for t in chosen for p in t["phases"].values()),
        phases={k:{v:stats(r[v] for r in group) for v in group[0]} for k,group in phases.items()})
business={}
for backend in ["gpu","cpu"]:
    rows=latencies[backend]
    assert len(rows)==400 and len(groups[backend])==2
    phases={}
    for p,n in (("warm",120),("cold",20),("reuse",40),("sibling",20)):
        phases[p]={}
        for tool in ("ask","reports","both"):
            latency=[t for t in rows if t["phase"]==p and (t["tool"]==tool or tool=="both")]
            assert len(latency)==n*(2 if tool=="both" else 1)
            phases[p][tool]={k:stats(row[k] for row in latency) for k in ("focusedMs","committedMs")}
    res={}
    for key in groups[backend][0]["resources"]:
        records=[recalc(run["resources"][key],machine["logical"]) for run in groups[backend]]
        res[key]={k:round(statistics.mean(r[k] for r in records),5) for k in records[0]}
        assert records[0]["processes"]==records[1]["processes"]
    scroll=[d["resources"]["scrollBoth"] for d in groups[backend]]
    business[backend]=dict(phases=res,latency=phases,
        scrollRows=statistics.mean(s["last"]-s["first"] for s in scroll),
        retiredSeconds=statistics.mean(g["retiredAfterSeconds"] for g in groups[backend]))
pooled=dict(common=merged,helper=business,executables=executables,machine=machine,checks=checks,
            sourceSHA256=hashes,cohorts=versions,timepoints=timepoints)
out.mkdir()
(out/"summary.json").write_text(json.dumps(pooled,ensure_ascii=False,indent=2)+"\n",encoding="utf8")
template=(ev/"probes/dashboard.html").read_text(encoding="utf8")
template=template.replace("同频 · 灵动岛　/　Windows x64","同频 · 灵动岛　/　Windows x64　/　两轮合并")
template=template.replace("每版独立启动四次","每版独立启动八次")
template=template.replace("每种业务压力场景为一次有限采样。","业务窗口资源为两轮均值，分位数按两轮原始延迟合并计算。")
template=template.replace("关窗后 '+fmt(host.retiredSeconds)","关窗后平均 '+fmt(host.retiredSeconds)")
(out/"comparison.html").write_text(template.replace("%DATA%",json.dumps(pooled,ensure_ascii=True)),encoding="utf8")
print(json.dumps(checks))
for client,v in merged.items():
    print(client,v["phases"]["idle"]["private"]["median"],v["phases"]["openClose"]["cpuMachine"]["median"])
for client,v in business.items():
    print(client,{k:r["both"]["committedMs"]["p95"] for k,r in v["latency"].items()})
