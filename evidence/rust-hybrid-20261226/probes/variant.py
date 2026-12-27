"""Use the repository's unchanged interactive checks for a hash-verified candidate in temp."""
from pathlib import Path
import runpy
import sys

ev=Path(__file__).resolve().parents[1]
root=ev.parents[1]
sys.path.insert(0,str(root/"scripts/hybrid-qa"))
import desktop as d

def bind(tag):
    candidate=ev/"temp"/tag
    assert candidate.resolve().parent==ev/"temp"
    d.Run.start.__globals__["ROOT"]=candidate
    d.HOST=candidate/"dist/desktop/samewave-business.exe"
    d.ISLAND=candidate/"dist/desktop/samewave-island.exe"
    assert d.sha(d.ISLAND)==d.sha(root/"dist/desktop/samewave-island.exe")

if __name__=="__main__":
    tag,out,backend,suite,*extra=sys.argv[1:]
    bind(tag)
    entry=root/"scripts/qa-hybrid.py"
    dest=(ev/out).resolve()
    if dest.parent!=ev or dest.exists():
        raise ValueError("Use a fresh evidence directory")
    sys.argv=[str(entry),"--output",str(dest),"--backend",backend,"--suite",suite,"--island-sha",d.sha(d.ISLAND),
              "--business-sha",d.sha(d.HOST),*extra]
    runpy.run_path(str(entry),run_name="__main__")
