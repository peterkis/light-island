"""Reconcile release 37 against exact app/renderer hashes and owned QA results."""
from pathlib import Path
from hashlib import sha256
import json
from zipfile import ZipFile

ev=Path(__file__).resolve().parents[1]
root=ev.parents[1]
temp=ev/"temp"
refs={}

def read(p):
    path=(ev/p).resolve()
    assert ev in path.parents
    data=path.read_bytes()
    refs[p]=sha256(data).hexdigest()
    return json.loads(data)

def hashfile(path):
    return sha256(path.read_bytes()).hexdigest()

def passed(tag):
    r=read(tag+"/results.json")
    assert r["status"]=="PASS" and not r.get("remainingApps") and not r.get("remainingListeners"),tag
    return r

release=read("hybrid37-delivery.json")
inner=release["files"]
tree=read("hybrid37-tree.json")
assert release["tree"]==refs["hybrid37-tree.json"]
for name,value in tree["sha256"].items():
    assert hashfile(root/name)==value,name
assert release["archive"]==hashfile(root/release["output"])
with ZipFile(root/release["output"]) as package:
    assert package.testzip() is None
    assert {entry.split("/",1)[1]:sha256(package.read(entry)).hexdigest() for entry in package.namelist()}==inner
a,b,w=inner["samewave-island.exe"],inner["samewave-business.exe"],hashfile(root/"dist/desktop/samewave-workbench.exe")
binaries={"samewave-island.exe":a,"samewave-business.exe":b,"samewave-workbench.exe":w}
for exe,value in binaries.items():
    assert hashfile(root/"dist/desktop"/exe)==value
assert hashfile(root/"business-host/target/release/samewave-business.exe")==b
assert hashfile(root/"native-island/target/release/samewave-island.exe")==a
original=read("hybrid36-qa2-tree.json")["sha256"]
delta=sorted(k for k in original.keys()|tree["sha256"].keys() if original.get(k)!=tree["sha256"].get(k))
assert all(n.startswith("business-host/src/") or n=="dist/desktop/samewave-business.exe" for n in delta)
old=read("verification.json")
for exe in ("samewave-island.exe","samewave-workbench.exe"):
    assert old["executables"][exe]==binaries[exe]
assert old["executables"]["samewave-business.exe"]!=b
assert read("hybrid37-handshake.json")["sha256"]==b
assert read("hybrid37-handshake.json")["status"]=="PASS"
port=passed("portable37")
assert port["archive"]==release["archive"] and port["island"]==a and port["business"]==b
assert not port["flags"] and not port["listeners"] and port["exit"]==0
for key in ["kit-fmt37","kit-clippy37","kit-test37","build-assistant37","island-units05","island-devices05",
            "island-clippy03","legacy-test01","legacy-clippy01","workbench-test01","workbench-clippy01",
            "npm-check02","browser-full01","frames03"]:
    assert int((temp/(key+".exit")).read_text())==0,key
    refs["temp/"+key+".log"]=hashfile(temp/(key+".log"))
assert "11 passed; 0 failed" in (temp/"kit-test37.log").read_text(encoding="utf8")
assert read("generation-integrity.json")
for item in read("generation-integrity.json"):
    assert item["identical"] and hashfile(root/item["path"])==hashfile(temp/"before-build-inputs"/item["path"])
for tag in ["native-default02","native-gpu01","drag-cpu02","drag-cpu04","drag-gpu02","drag-loss01","drag-pill01",
            "paths01/auto","paths01/cpu","paths01/liquid","paths01/no-device","paths01/device-loss"]:
    r=passed(tag)
    for launch in r["launches"]:
        exe=Path(launch["executable"]).name
        assert launch["sha256"]==binaries[exe],tag
        if exe=="samewave-island.exe":
            assert not launch["children"] and not launch["beforeShutdown"],tag
assert read("still01/pairs.json")["status"]=="PASS"
frames=read("frame-summary.json")
assert frames["byteEqualToPrevious"]==frames["geometryEqualToPrevious"]==13112
assert frames["cpuGpuPairs"]==frames["sameBytesWithinPair"]==6556 and frames["newChangedPixels"]==0
assert hashfile(temp/"hybrid-qa03.exe")==frames["qaSHA256"]
residuals=read("original/residuals.json")
assert residuals["sha256"]==frames["qaSHA256"]
for mode in ("classic","standard"):
    report=read("portable-"+mode+".json")
    assert report["status"]=="PASS" and not report["errors"] and not report["network"]
    assert len(report["samples"])==8
    assert report["htmlSha256"]==hashfile(root/"dist"/("samewave-hybrid36-"+mode+"-frames.html"))
checks={}
for tag in ["gpu-37-ui","cpu-37-ui","faults37","gpu-37-readers","cpu-37-readers","workbench37",
            "gpu-37-expiry","cpu-37-expiry","ready-empty-gpu01","ready-empty-cpu01","ready-mouse01"]:
    r=passed(tag)
    assert r["businessSHA256"]==b and r["helpers"] and all(h["sha256"]==b for h in r["helpers"])
    for launch in r["launches"]:
        assert launch["sha256"]==binaries[Path(launch["executable"]).name]
    evidence=checks[tag]={"checks":len(r["checks"]),"launches":len(r["launches"])}
    if r["suite"]=="readers":
        ms=[x["observedCloseMs"] for x in r["checks"] if "observedCloseMs" in x]
        assert len(ms)==7
        evidence["closeMs"]=[min(ms),max(ms)]
    if r["suite"]=="expiry":
        times=[x["seconds"] for x in r["checks"] if "seconds" in x]
        assert 7.7<=times[0]<=9.5 and 59.5<=times[1]<=61.5
        evidence["observedSeconds"]=times
for group in ["performance37","performance37-repeat","performance"]:
    p=read(group+"/summary.json")
    assert p["executables"]["helper"]==b and p["executables"]["hybrid"]==a
    assert read(group+"/report-check.json")["status"]=="PASS"
    for path,hashid in p["sourceSHA256"].items():
        assert hashid==hashfile(ev/path)
    checks[group]=p["checks"]
assert checks["performance"]["tests"]==32
recap={"status":"PASS","version":"hybrid37","exe":binaries,"zip":release["archive"],"tree":release["tree"],
       "businessOnlyChanges":delta,"checks":checks,"nativeEvidence":"verification.json",
       "renderRegression":frames["regression"],"originalStrictPixelResult":frames["rawOriginal"],
       "sourceSHA256":refs}
with (ev/"verification37.json").open("x",encoding="utf8") as f:
    json.dump(recap,f,indent=2,ensure_ascii=False)
    f.write("\n")
print("Verified",len(refs),"receipts and files. Strict original pixels:",frames["rawOriginal"])
