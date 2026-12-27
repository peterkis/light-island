"""Recalculate CPU time, memory and GPU attribution from the raw tree samples."""
import math
from statistics import mean, median

def stats(values):
    v=sorted(values)
    if not v:
        return None
    assert all(math.isfinite(x) and x>=0 for x in v)
    return {"n":len(v),"mean":round(mean(v),3),"min":round(v[0],3),"max":round(v[-1],3),
            "median":round(median(v),3),"p95":round(v[math.ceil(.95*len(v))-1],3)}

def recalc(item,ncpu):
    rows=item["samples"]
    times=[s["ms"] for s in rows]
    seconds=(times[-1]-times[0])/1000
    gaps=[b-a for a,b in zip(times,times[1:])]
    assert seconds>0 and min(gaps)>0
    members=set().union(*(row["processes"] for row in rows))
    cpu=0.
    for key in members:
        seen=[row["processes"][key] for row in rows if key in row["processes"]]
        assert len({(i["created"],i["pid"]) for i in seen})==1
        cpu+=seen[-1]["cpu"]-seen[0]["cpu"]
    value={"seconds":round(seconds,3),"samples":len(times),"largestGapMs":round(max(gaps),3),
           "processes":max(len(r["processes"]) for r in rows),
           "cpuMachine":round(cpu/seconds/ncpu*100,5),"cpuOneCore":round(cpu/seconds*100,4)}
    for field in ["private","ws"]:
        chunks=[sum(x[field] for x in row["processes"].values())/1048576 for row in rows]
        value[field]=round(mean(chunks),3)
        value[field+"Peak"]=round(max(chunks),3)
    value["shared"]=round(mean(s["gpu"]["sharedMiB"] for s in rows[1:]),3)
    value["gpuCommitted"]=round(mean(s["gpu"]["committedMiB"] for s in rows[1:]),3)
    value["dedicated"]=round(mean(s["gpu"]["dedicatedMiB"] for s in rows[1:]),3)
    value["gpu"]=round(sum(g*r["gpu"]["busiestEnginePct"] for g,r in zip(gaps,rows[1:]))/(times[-1]-times[0]),4)
    m=item["metrics"]["tree"]
    assert value["private"]==m["privateMiB"]["mean"] and value["ws"]==m["workingSetMiB"]["mean"]
    assert abs(value["cpuMachine"]-m["cpuMachinePct"])<.001 and value["processes"]==item["maxProcesses"]
    return value
