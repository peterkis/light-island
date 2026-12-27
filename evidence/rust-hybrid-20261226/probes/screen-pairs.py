"""Compare every pixel in the bounded native witness captures, with no alignment."""
from hashlib import sha256
import json
from pathlib import Path
import sys

from PIL import Image, ImageChops

ev=Path(__file__).resolve().parents[1]
paired=sys.argv[1:]
scenes=["01-joined","02-draw","03-off","04-parked","05-bridge","06-merged"]
d=json.loads((ev/"hybrid36-delivery.json").read_text(encoding="utf8"))
sources={}
for tag in paired:
    path=ev/tag
    run=json.loads((path/"results.json").read_text(encoding="utf8"))
    assert run["status"]=="PASS" and run["launches"][0]["sha256"]==d["files"]["samewave-island.exe"]
    frames=run["frames"]
    assert [f["frame"] for f in frames]==scenes
    assert len({f["deadline"] for f in frames})==1 and len({tuple(f["box"]) for f in frames})==1
    for f in frames:
        assert sha256((path/(f["frame"]+".png")).read_bytes()).hexdigest()==f["sha256"]
    sources[tag]=dict(driver=run["driverSHA256"],mode=run["renderer"],
                      frames=frames,oneTimerDeadline=True,checks=run["checks"])
results=[]
for i,a in enumerate(paired):
    for b in paired[i+1:]:
        differences=[]
        for key in scenes:
            aa=ev/a/(key+".png")
            bb=ev/b/(key+".png")
            with Image.open(aa) as left,Image.open(bb) as right:
                assert left.size==right.size and left.mode==right.mode
                bands=ImageChops.difference(left,right).split()
                diff=bands[0]
                for channel in bands[1:]:
                    diff=ImageChops.lighter(diff,channel)
                differences.append(dict(scene=key,byteMatch=aa.read_bytes()==bb.read_bytes(),size=list(left.size),
                    visibleDifferencePixels=sum(diff.histogram()[1:]),bounds=diff.getbbox(),maxChannelDelta=diff.getextrema()[1]))
        results.append(dict(first=a,second=b,allSixExact=all(d["byteMatch"] for d in differences),details=differences))
out=dict(scope="Unmodified Windows captures. Clock runs in real time. Different second boundaries may differ.",
         sources=sources,comparisons=results)
dest=ev/("screen-"+"-".join(paired)+".json")
with dest.open("x",encoding="utf8") as f:
    json.dump(out,f,ensure_ascii=False,indent=2)
    f.write("\n")
for p in results:
    print(p["first"],p["second"],p["allSixExact"],[c["visibleDifferencePixels"] for c in p["details"]])
