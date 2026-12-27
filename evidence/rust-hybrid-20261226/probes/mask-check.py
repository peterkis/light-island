"""Compare time to concealment with and without a second global hotkey."""
from pathlib import Path
from types import SimpleNamespace
import sys

EV=Path(__file__).resolve().parents[1]
sys.path.insert(0,str(EV.parents[1]/"scripts/hybrid-qa"))
from desktop import Probe, REPORTS, diag, clock, sha, ISLAND, HOST, require

out=(EV/sys.argv[1]).resolve()
require(out.parent==EV and not out.exists(),"Fresh task evidence only")
out.mkdir()
p=Probe(out,17330,SimpleNamespace(business_sha=sha(HOST),island_sha=sha(ISLAND),suite="mask-diagnostic"))
try:
    p.setup()
    p.launch("--business-renderer=cpu","--business-idle-ms=200")
    h=p.show(REPORTS,2)
    p.expect(h,"Rows",1200)
    observations=[]
    for duplicate in [False,True]:
        start=clock()
        p.key(h,13)
        p.expect(h,"Items",4)
        due=diag(h,"Expiry")
        before=diag(h,"MaskDue")
        p.settle(3.5)
        if duplicate:
            require(p.show(REPORTS,2)==h,"Window changed")
        after=diag(h,"MaskDue")
        p.expect(h,"Masked",1,14)
        age=round(clock()-start,3)
        require(diag(h,"Expiry")==due,"Reading lifetime changed")
        observations.append(age)
        p.passed("measured concealment",duplicate=duplicate,seconds=age,maskDueBefore=before,
                 maskDueAfter=after,absoluteReadDeadlineUnchanged=True)
        p.key(h,27)
        p.expect(h,"Expiry",0)
    p.close(h)
    p.retired()
    p.stop("island")
    p.report["observations"]=observations
    p.report["status"]="PASS" if all(7.7<=x<9 for x in observations) else "RED"
finally:
    p.teardown()
print(p.report["status"],p.report.get("observations"))
if p.report["status"]!="PASS":
    sys.exit(1)
