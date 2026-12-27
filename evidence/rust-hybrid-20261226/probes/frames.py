"""Reconcile the same-build comparisons, full coverage and per-backend paths."""
import hashlib
import json
from pathlib import Path

ev=Path(__file__).resolve().parents[1]
frozen=ev.parent/"rust-island-gpu-20261226"
root=ev.parents[1]
digests={}
def load(p):
    data=p.read_bytes()
    digests[p.relative_to(root).as_posix()]=hashlib.sha256(data).hexdigest()
    return json.loads(data)
frames=load(ev/"frames03/results.json")
scope=load(ev/"original/scope-final.json")
prior=load(frozen/"gpui35-modes.json")
assert frames["status"]=="PASS"
assert frames["qaExecutableSHA256"]==scope["executable"]
assert scope["reference"].lower()==prior["referenceSHA256"]
assert frames["previousQAExecutable"]==prior["qaExecutableSHA256"]
assert frames["frames"]==frames["bytesIdentical"]==frames["geometryExact"]==13112
assert frames["changedPixels"]==0
modes={}
for key in ("classic","standard"):
    ref=scope["comparisons"][key]
    record=load(ev/"original"/(ref["run"]+".json"))
    assert record["sha256"]==scope["executable"]
    assert ref["required"]==prior[key]["required"] and ref["accepted"]==prior[key]["accepted"]
    assert ref["geometry"]["sizeMismatches"]==prior[key]["sizeMismatches"]
    checks=load(ev/"original/temp"/ref["run"]/"viewer-check.json")
    assert checks["offline"] and not checks["errors"] and len(checks["tested"])==8
    assert {t["name"] for t in checks["tested"]}=={t["name"] for t in record["tracks"]}
    modes[key]={"original":ref,"viewer":"original/temp/"+ref["run"]+"/viewer.html",
                "differencePct":round(100*ref["required"]["changed"]/ref["required"]["visible"],6),
                "equalToPriorSummary":True}
pairs=0
pose=[]
for cpu in frames["tracks"]:
    if cpu["renderer"]!="cpu":
        continue
    gpu,=[t for t in frames["tracks"] if t["name"]==cpu["name"] and t["renderer"]=="gpu"]
    assert gpu["orderedImagesSHA256"]["after"]==cpu["orderedImagesSHA256"]["after"]
    assert gpu["timelineSHA256"]==cpu["timelineSHA256"]
    assert gpu["frames"]==cpu["frames"]
    assert gpu["observed"]["engine"]=="gpui_renderer_d3d11" and gpu["observed"]["adapter"]
    pairs+=cpu["frames"]
    if cpu["name"].startswith("gpui35-"):
        pose.append({"name":cpu["name"],"pairs":cpu["frames"],"scale":cpu["scale"],"effects":cpu["effects"],
                     "shadows":cpu["observed"]["shadows"],"companionFrames":cpu["observed"]["companionFrames"]})
assert pairs==6556 and len(pose)==7
report=dict(regression="PASS",rawOriginal={k:v["original"]["scopeStatus"] for k,v in modes.items()},
            qaSHA256=scope["executable"],byteEqualToPrevious=frames["bytesIdentical"],geometryEqualToPrevious=frames["geometryExact"],
            newChangedPixels=0,cpuGpuPairs=pairs,sameBytesWithinPair=pairs,liquidPoses=pose,appearance=modes,sources=digests)
with (ev/"frame-summary.json").open("x",encoding="utf-8") as f:
    json.dump(report,f,ensure_ascii=False,indent=2)
    f.write("\n")
print("Regression",report["regression"],"pairs",pairs,"original",report["rawOriginal"])
