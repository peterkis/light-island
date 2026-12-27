# /// script
# requires-python = ">=3.11"
# dependencies = ["pillow>=10", "psutil>=6"]
# ///
"""Bounded diagnostic for an observed DXGI endpoint, separate from scoring."""
from pathlib import Path
import sys, json, os, runpy, time
import ctypes as C
from ctypes import wintypes as W
import subprocess

ROOT=Path(__file__).resolve().parents[3]
bench=runpy.run_path(str(ROOT/"scripts/compare-island-performance.py"))
qa=bench["qa"]
Run,Witness,require,wait,USER,owner,applications,listeners,rect,sha=(
    qa[n] for n in ("Run","Witness","require","wait","USER","owner","applications","listeners","rect","sha"))
observer=ROOT/"native-island/target/release/examples/motion_trace.exe"


def run_probe(r,attempts):
    r.start("island")
    r.launch_service()
    r.connected()
    wait("Ready preview",lambda:any(c["role"]=="preview" for c in r.request()["clients"]),20,interval=.2)
    r.await_qa("Settled",1)
    region=bench["Region"]()
    r.report["status"]="RED"
    r.report["traces"]=[]
    r.save()
    h=r.h
    p=r.verify("island")
    def state():
        return dict(region=region.sample(h,p.pid),visible=bool(USER.IsWindowVisible(h)),
                    **{k:r.qa(k) for k in ("Renderer","Scene","GpuFrames","GpuiFrames","Settled","Motion","Online")})
    def view(up):
        r.send("view",mode="timer" if up else "compact")
    try:
        with Witness(r) as plate:
            plate.root.title("Samewave synthetic motion witness")
            plate.root.update()
            plate.plate=USER.GetAncestor(plate.root.winfo_id(),2)
            plate.top(200)
            for i in range(4):
                view(i%2==0)
                r.await_qa("Scene",4 if i%2==0 else 1)
                r.await_qa("Settled",1)
                plate.settle(130)
            for i in range(attempts):
                plate.top(160)
                rec=dict(i=i,opening=i%2==0,preceding=state())
                r.report["traces"].append(rec)
                with subprocess.Popen([str(observer),str(h),str(p.pid),str(plate.plate),str(os.getpid())],
                    cwd=ROOT,stdout=subprocess.PIPE,stderr=subprocess.PIPE,text=True,
                    creationflags=subprocess.CREATE_NO_WINDOW) as child:
                    line=child.stdout.readline()
                    if not line.startswith("READY "):
                        raise RuntimeError("Observer not ready: "+child.stderr.read(200))
                    rec["before"]=state()
                    view(rec["opening"])
                    start=time.monotonic()
                    pts=[]
                    while child.poll() is None and time.monotonic()-start<1.55:
                        if "--no-pump" not in sys.argv:
                            plate.root.update()
                        pts.append([round((time.monotonic()-start)*1000,2),state()])
                        time.sleep(.05)
                    raw,err=child.communicate(timeout=5)
                    rec["samples"]=pts
                    rec["after"]=state()
                    require(child.returncode==0,err[:256])
                    v=json.loads(raw)
                rec["dxgi"]=v
                r.save()
                expected=374 if rec["opening"] else 126
                plate.settle(230)
                rec["tail"]=state()
                img=plate.capture()
                y=round(5*plate.s)
                rec["gdi"]=sum(max(img.getpixel((x,y))[:3])<60 for x in range(img.width))
                rec["ok"]=abs(v["final"]/plate.s-expected)<=12
                r.save()
                print(i,v["initial"],v["final"],rec["gdi"],len(v["changesUsWidthAccumulated"]),rec["after"],flush=True)
                if not rec["ok"]:
                    break
    finally:
        region.close()
    r.stop("workbench")
    r.stop("island")
    require(all(t["ok"] for t in r.report["traces"]),"Endpoint differed")
    r.report["status"]="PASS"


def main():
    name=sys.argv[1]
    assert name.isalnum() or name.replace("-","").isalnum()
    port=17328
    out=Path(__file__).resolve().parents[1]/"performance"/name
    require(not applications() and not listeners(port) and not USER.FindWindowW("Samewave.NativeIsland",None),"Occupied")
    require(not out.exists(),"New output only")
    r=Run(out,port,False,sys.argv[2])
    r.report.update(driver=sha(Path(__file__)),observer=sha(observer),pump="--no-pump" not in sys.argv)
    try:
        run_probe(r,int(sys.argv[3]))
    except Exception as exc:
        r.report.update(failure=str(exc),status="RED")
        raise
    finally:
        r.cleanup()
        r.save()


if __name__=="__main__":
    main()
