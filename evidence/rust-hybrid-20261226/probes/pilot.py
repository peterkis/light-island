"""Measure only an isolated pilot pair. No replacement of dist/desktop."""
from pathlib import Path
import json
import sys
from types import SimpleNamespace

ev=Path(__file__).resolve().parents[1]
root=ev.parents[1]
sys.path.insert(0,str(root/"scripts/hybrid-qa"))
import desktop as d
from desktop import Probe,diag,ASK,REPORTS,sha,require,clock,KINDS
from benchmark import stats

tag=sys.argv[1]
candidate=ev/"temp"/tag
out=ev/sys.argv[2]
backend=sys.argv[3]
cycles=int(sys.argv[4])
assert candidate.resolve().parent==ev/"temp" and out.resolve().parent==ev
assert cycles>=1 and backend in ("gpu","cpu")
out.mkdir()
d.Run.start.__globals__["ROOT"]=candidate
d.HOST=candidate/"dist/desktop/samewave-business.exe"
d.ISLAND=candidate/"dist/desktop/samewave-island.exe"
assert sha(d.ISLAND)==sha(root/"dist/desktop/samewave-island.exe")
args=SimpleNamespace(business_sha=sha(d.HOST),island_sha=sha(d.ISLAND),suite="development-latency-probe")
p=Probe(out,17330,args)
p.report.update(candidate=tag,case=backend,cycles=cycles,pilotCode=sha(Path(__file__)))
try:
    p.setup()
    p.launch("--business-idle-ms=1000","--business-renderer="+("auto" if backend=="gpu" else "cpu"))
    for i in range(cycles):
        order=[ASK,REPORTS] if i%2==0 else [REPORTS,ASK]
        first=True
        for n in range(5):
            for tool in order:
                h=p.wake_to_input(tool,"cold" if first else "warm",1 if backend=="gpu" else 2)
                first=False
                t=p.report["latency"][-1]
                t["cycle"]=i
                t["build"]=diag(h,"BuildUs")/1000
                t["ready"]=diag(h,"ReadyUs")/1000
                t["rest"]=t["focusedMs"]-t["ready"]
                t["after"]=t["committedMs"]-t["focusedMs"]
                t["shell"]=diag(h,"Prepared")
                p.close(h)
                p.settle(.12)
        p.retired()
        p.save()
    p.stop("island")
    for name in KINDS.values():
        sample=[r for r in p.report["latency"] if r["phase"]=="warm" and r["tool"]==name]
        p.report[name]={k:stats([x[k] for x in sample]) for k in ("build","ready","rest","focusedMs","committedMs","after")}
        print(name,"n",len(sample),*(f"{k} {x['median']:.1f}/{x['p95']:.1f}" for k,x in p.report[name].items()))
    p.report["status"]="PASS"
except Exception as exc:
    p.report["failure"]=str(exc)
    raise
finally:
    p.teardown()
