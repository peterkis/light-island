# /// script
# requires-python = ">=3.11"
# dependencies = ["pillow>=10", "psutil>=6"]
# ///
"""Bounded Windows QA and benchmarks. See docs/RUST-HYBRID.md for the test matrix."""
import argparse
from pathlib import Path
import sys
import traceback

SCRIPTS = Path(__file__).resolve().parent
sys.path.insert(0, str(SCRIPTS/"hybrid-qa"))
from desktop import ROOT, Probe, require, sha, diag, USER, owner
from behavior import functional, faults, expiry
from reader import readers, workbench
from benchmark import latency, resources


def main():
    ap=argparse.ArgumentParser(description=__doc__)
    ap.add_argument("--output",required=True,type=Path)
    ap.add_argument("--port",type=int,choices=range(17323,17333),default=17330)
    ap.add_argument("--island-sha",required=True)
    ap.add_argument("--business-sha",required=True)
    ap.add_argument("--backend",choices=["gpu","cpu"],default="gpu")
    ap.add_argument("--suite",choices=["functional","faults","readers","workbench","expiry","latency","resources"],required=True)
    ap.add_argument("--smoke",action="store_true",help="Fewer performance observations. Marked as smoke.")
    args=ap.parse_args()
    out=args.output.resolve()
    require((ROOT/"evidence").resolve() in out.parents and not out.exists(),"Use a new evidence directory")
    require(args.suite not in ("faults","workbench") or args.backend=="gpu","This suite requires a hardware start")
    out.mkdir(parents=True)
    p=Probe(out,args.port,args)
    p.report["testHarness"]={str(k.relative_to(ROOT)):sha(k) for k in
        [Path(__file__),*sorted((SCRIPTS/"hybrid-qa").glob("*.py")),SCRIPTS/"compare-island-performance.py",
         SCRIPTS/"island_gpu_counters.py",SCRIPTS/"qa-native-rust.py"]}
    p.report.update(smoke=args.smoke,expectedBusinessBackend=args.backend)
    try:
        p.setup()
        sw=args.backend=="cpu"
        if args.suite=="functional":
            functional(p,sw)
        elif args.suite=="workbench":
            workbench(p)
        elif args.suite=="faults":
            faults(p)
        elif args.suite=="readers":
            readers(p,sw)
        elif args.suite=="expiry":
            expiry(p,sw)
        else:
            (latency if args.suite=="latency" else resources)(p,2 if sw else 1,args.smoke)
        p.report["status"]="PASS"
    except Exception as error:
        p.report.update(failure=str(error),traceback=traceback.format_exc())
        if "island" in p.live and hasattr(p,"h") and owner(p.h)==p.live["island"][0].pid:
            p.report["islandAtFailure"]={k:p.qa(k) for k in ("BusinessState","BusinessWindows","BusinessPid",
                 "BusinessStarts","BusinessPending","Renderer","Scene","Motion","Hotkeys","Online","Timer")}
            h=USER.GetForegroundWindow()
            if h and p.qa("BusinessPid") and owner(h)==p.qa("BusinessPid"):
                p.report["toolAtFailure"]={k:diag(h,k) for k in ("Kind","Focus","Phase","Input","Output","Rows",
                                    "Renderer","Source","Selection","Items","Hits","Filter","Loading","ListFirst","Masked")}
        p.save()
        raise
    finally:
        p.teardown()
    require(p.report["status"]=="PASS","Incomplete teardown")
    print(p.report["status"],args.suite,args.backend,str(out),flush=True)


if __name__=="__main__":
    main()
