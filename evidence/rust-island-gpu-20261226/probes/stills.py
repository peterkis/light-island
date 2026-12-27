# /// script
# requires-python = ">=3.11"
# dependencies = ["pillow>=10", "psutil>=6"]
# ///
"""Measure the same synthetic frame repeatedly only after the shell reports rest."""
import argparse
import ctypes as C
from ctypes import wintypes as W
import json
import os
from pathlib import Path
import runpy
import time
from PIL import Image, ImageChops, ImageStat

ROOT=Path(__file__).resolve().parents[3]
qa=runpy.run_path(str(ROOT/'scripts/qa-native-rust.py'))
Run,Witness,USER,require,applications,listeners,rect,sha,owner,cursor=[qa[x] for x in
    ("Run","Witness","USER","require","applications","listeners","rect","sha","owner","cursor")]


def compare(a,b):
    error=ImageChops.difference(a.convert("RGB"),b.convert("RGB"))
    w,h=error.size
    # Screen is cropped to the owned 488 x 215 DIP test area. Avoid all
    # antialias fringes when attributing differences to the interior.
    def report(img):
        peak=max(x[1] for x in img.getextrema())
        r,g,b=img.split()
        channel=ImageChops.lighter(ImageChops.lighter(r,g),b)
        hist=channel.histogram()
        return {"changed":sum(hist[1:]),"bounds":channel.getbbox(),"peak":peak,
                "sum":sum(ImageStat.Stat(channel).sum)}
    s=w/488.
    inner=error.crop(tuple(round(v*s) for v in (100,4,388,156)))
    shadow=error.copy()
    shadow.paste((0,0,0),tuple(round(v*s) for v in (39,0,449,171)))
    return {"all":report(error),"inside":report(inner),"outside":report(shadow)}


class Still(Witness):
    def collect(self):
        r=self.run
        self.root.update()
        self.plate=USER.GetAncestor(self.root.winfo_id(),2)
        require(owner(self.plate)==os.getpid(),"Lost synthetic background")
        self.top()
        require(not self.on_island(),"Existing pointer near island")
        self.settle(300)
        self.capture("idle")
        records=[]
        for i in range(3):
            t=time.monotonic()
            r.send("view",mode="timer")
            r.await_qa("Scene",4)
            r.await_qa("Settled",1)
            rest=(time.monotonic()-t)*1000
            self.settle(170)
            first=self.capture(f"still-{i}")
            self.settle(150)
            other=self.capture(f"repeat-{i}")
            require(r.qa("Settled")==1 and r.qa("Motion")==1 and r.qa("Timer")==1
                    and not self.on_island() and rect(self.h)==self.baseline,"Conditions changed")
            records.append((r.renderer,i,first))
            r.passed(f"reported rest {i}",elapsedMs=round(rest,1),repeat=compare(first,other))
            r.send("view",mode="compact")
            r.await_qa("Scene",1)
            r.await_qa("Settled",1)
            self.settle(160)
        return records

    def on_island(self):
        x,y=cursor()
        return abs(x-self.x)<round(218*self.s) and 0<=y<=round(192*self.s)


def main():
    parser=argparse.ArgumentParser()
    parser.add_argument("out",type=Path)
    parser.add_argument("--modes",nargs="+",default=["cpu","gpu"],choices=["cpu","gpu","device-loss","no-device"])
    args=parser.parse_args()
    base=args.out.resolve()
    require(ROOT/"evidence" in base.parents and not base.exists(),"Use a new task folder")
    port=17326
    records=[]
    receipt={"trials":[],"comparisons":[],"status":"RED","driver":sha(Path(__file__))}
    for mode in args.modes:
        require(not applications() and not listeners(port) and not USER.FindWindowW("Samewave.NativeIsland",None),
                "Prior application remains untouched")
        r=Run(base/mode,port,False,mode,False)
        r.report["driver"]=sha(Path(__file__))
        r.save()
        try:
            r.start("island")
            r.launch_service()
            r.connected()
            r.report["status"]="RED"
            with Still(r) as screen:
                records.extend(screen.collect())
            r.stop("island")
            r.stop("workbench")
            r.report["status"]="PASS"
        except Exception as exc:
            r.report.update(failure=str(exc),status="RED")
            raise
        finally:
            r.cleanup()
            if r.report.get("cleanupIssues") or r.report.get("remainingApps",True) or r.report.get("remainingListeners",True):
                r.report["status"]="CLEANUP_FAILURE"
            r.save()
        require(r.report["status"]=="PASS","Cleanup failed")
        receipt["trials"].extend(r.report["checks"])
    for i,(mode,index,img) in enumerate(records):
        for m,j,b in records[i+1:]:
            report=compare(img,b)
            report.update(first=f"{mode}-{index}",second=f"{m}-{j}")
            receipt["comparisons"].append(report)
            print(report["first"],report["second"],*[report[k]["changed"] for k in ["all","inside","outside"]],report["all"]["peak"])
    ok=all(not t["repeat"]["all"]["changed"] for t in receipt["trials"])
    receipt["status"]="PASS" if ok and all(x["all"]["changed"]==0 for x in receipt["comparisons"]) else "RED"
    (base/"pairs.json").write_text(json.dumps(receipt,indent=2)+"\n", encoding="utf-8")
    require(receipt["status"]=="PASS","Different settled frames")


if __name__=="__main__":
    main()
