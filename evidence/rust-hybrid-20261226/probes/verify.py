"""Verify the final evidence against the measured pair. Older failures remain separate."""
import hashlib
from pathlib import Path
import json
import re

ev=Path(__file__).resolve().parents[1]
root=ev.parents[1]
tmp=ev/"temp"
inputs={}

def digest(path):
    return hashlib.sha256(path.read_bytes()).hexdigest()

def read(path):
    inputs[path.relative_to(root).as_posix()]=digest(path)
    return json.loads(path.read_text(encoding="utf-8-sig"))

def log(tag):
    f=tmp/(tag+".log")
    inputs[f.relative_to(root).as_posix()]=digest(f)
    return f.read_text(encoding="utf-8-sig",errors="replace")

def command(tag):
    assert int((tmp/(tag+".exit")).read_text())==0,tag
    return log(tag)

def receipt(tag):
    r=read(ev/tag/"results.json")
    assert r["status"]=="PASS",tag
    assert not r.get("remainingApps") and not r.get("remainingListeners"),tag
    return r

delivery=read(ev/"hybrid36-delivery.json")
assert digest(root/delivery["output"])==delivery["archive"]
assert digest(ev/"hybrid36-tree.json")==delivery["tree"]
source=read(ev/"hybrid36-tree.json")
verified=read(ev/"hybrid36-qa2-tree.json")
assert verified["sha256"].keys()==source["sha256"].keys()
delta=[f for f in source["sha256"] if source["sha256"][f]!=verified["sha256"][f]]
assert delta==["scripts/qa-native-rust.py"],delta
for file,hashcode in source["sha256"].items():
    # Preserve both the original test driver and its corrected backend
    # assertion. Every executable and every engine input must still match.
    old=tmp/"package-probes"/file if file.startswith("scripts/") else root/file
    assert digest(old)==hashcode,file
    assert digest(root/file)==verified["sha256"][file],file
before=read(ev/"before.json")
for file,hashcode in before.items():
    assert digest(tmp/"previous"/file)==hashcode,file
island=delivery["files"]["samewave-island.exe"]
host=delivery["files"]["samewave-business.exe"]
workbench=digest(root/"dist/desktop/samewave-workbench.exe")
launchable={"samewave-island.exe":island,"samewave-business.exe":host,"samewave-workbench.exe":workbench}
for exe,fingerprint in launchable.items():
    assert digest(root/"dist/desktop"/exe)==fingerprint
hand=read(ev/"hybrid36-handshake.json")
assert hand["status"]=="PASS" and hand["sha256"]==host
assert all(t["code"]==0 for t in hand["launches"])
checks={}
for tag,total in [("island-units05",189),("island-devices05",2),("kit-units04",11),
                  ("legacy-test01",21),("workbench-test01",15)]:
    txt=command(tag)
    completed=sum(map(int,re.findall(r"test result: ok\. (\d+) passed;",txt)))
    assert completed==total and "test result: FAILED" not in txt,tag
    checks[tag]=dict(status="PASS",passed=completed)
for tag in ["kit-clippy03","island-clippy03","legacy-clippy01","workbench-clippy01",
            "qa-parity-build03","island-product03"]:
    txt=command(tag)
    assert "Finished " in txt and "error:" not in txt,tag
    checks[tag]=dict(status="PASS")
for crate in ["native-island","business-host"]:
    assert not log(crate+"-fmt02").strip()
    checks[crate+"-fmt"]=dict(status="PASS")
text=command("npm-check02")
for token in ("260 passed","95 deterministic source cases verified",'"simulatorCodeAbsent": true','"separateCapabilities": true'):
    assert token in text,token
checks["npmCheck"]=dict(status="PASS",tests=260,sourceCases=95)
assert "pass 4" in log("parity-tests02") and "fail 0" in log("parity-tests02")
checks["comparisonTests"]=dict(status="PASS",passed=4)
assert "109 passed" in command("browser-full01")
browser=read(ev/"browser-full01/playwright-results.json")["stats"]
assert (browser["expected"],browser["unexpected"],browser["flaky"],browser["skipped"])==(109,0,0,0)
checks["chrome"]=browser
for file in read(ev/"generation-integrity.json"):
    name=file["path"]
    assert file["identical"] and digest(root/name)==digest(tmp/"before-build-inputs"/name),name
frames=read(ev/"frame-summary.json")
assert frames["regression"]=="PASS"
assert frames["qaSHA256"]==digest(tmp/"hybrid-qa03.exe")
assert "gpui" in log("frames03")
assert int((tmp/"original-final.exit").read_text())==1
assert all(value=="RED" for value in frames["rawOriginal"].values())
for tag in ["cpu-expiry02","gpu-expiry02","gpu-functional06","cpu-functional04","gpu-readers03",
            "cpu-readers03","faults04","workbench03"]:
    d=receipt(tag)
    assert d["businessSHA256"]==host and not d["smoke"]
    assert all(x["sha256"]==host for x in d["helpers"])
    for launch in d["launches"]:
        assert launch["sha256"]==launchable[Path(launch["executable"]).name],tag
    checks[tag]=dict(status=d["status"],assertionGroups=len(d["checks"]),helpers=len(d["helpers"]),
                     launchCount=len(d["launches"]),backend=d["expectedBusinessBackend"])
    if d["suite"]=="expiry":
        checks[tag]["timings"]=[c["seconds"] for c in d["checks"] if "seconds" in c]
    if d["suite"]=="readers":
        delays=[c["observedCloseMs"] for c in d["checks"] if "observedCloseMs" in c]
        assert len(delays)==7
        checks[tag]["observedCloseMs"]={"min":min(delays),"max":max(delays)}
for tag in ["mask-before","mask-after"]:
    r=read(ev/tag/"results.json")
    assert r["status"]==("RED" if tag=="mask-before" else "PASS")
    if tag=="mask-after":
        assert r["businessSHA256"]==host and r["launches"][0]["sha256"]==island
        assert all(v["maskDueBefore"]==v["maskDueAfter"] for v in r["checks"] if "maskDueBefore" in v)
    checks[tag]=dict(status=r["status"],observedSeconds=r["observations"])


def native(tag):
    r=receipt(tag)
    for launch in r["launches"]:
        assert launch["sha256"]==launchable[Path(launch["executable"]).name],tag
    return dict(status="PASS",groups=len(r["checks"]),mode=r["renderer"])

def portable(tag):
    record=receipt(tag)
    assert record["archive"]==delivery["archive"] and record["island"]==island and record["business"]==host
    assert not record["flags"] and not record["listeners"] and record["exit"]==0
    return dict(status="PASS",groups=len(record["checks"]))

def store(report,name):
    with (ev/name).open("x",encoding="utf8") as f:
        json.dump(report,f,indent=2,ensure_ascii=False)
        f.write("\n")
    print(name,len(checks),"checks")

if __name__=="__main__":
    import sys
    for mode in sys.argv[1:]:
        if mode.startswith("portable"):
            checks[mode]=portable(mode)
        elif mode.startswith("paths"):
            for result in sorted((ev/mode).glob("*/results.json")):
                tag=result.parent.relative_to(ev).as_posix()
                checks[tag]=native(tag)
        elif mode.startswith("still"):
            data=read(ev/mode/"pairs.json")
            assert data["status"]=="PASS"
            checks[mode]=dict(status="PASS",pairs=len(data["comparisons"]))
        else:
            checks[mode]=native(mode)
    record=dict(version="hybrid36",executables=launchable,verificationDriverDelta=delta,measurements=checks,frames=frames,
                archive=delivery["archive"],artifacts=inputs)
    store(record,"verification.json" if len(sys.argv)>1 else "business-verification.json")
