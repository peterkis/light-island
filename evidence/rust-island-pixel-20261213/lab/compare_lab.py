"""Compare independent Rust probe outputs with unchanged Chrome samples."""
from PIL import Image, ImageChops,ImageStat
import json,sys,hashlib
from pathlib import Path
base=Path(__file__).resolve().parents[1]
ref=base/'parity/temp/lab'
qa8=base/'parity/temp/run-2026-12-12T20-53-35-472Z/lab'
baseline=json.loads((qa8/'pixels.json').read_text())
def sha(p): return hashlib.sha256(p.read_bytes()).hexdigest()
def sum_rgb(d):
 return int(sum(ImageStat.Stat(d).sum))
def analyze(variant):
 trial=base/'lab/temp'/variant
 rows=[]
 actual={}
 for r in baseline:
  name=r['id']+'.png';n=int(name[:4]);p=trial/name
  if not p.exists(): continue
  a=Image.open(ref/'reference'/name).convert('RGBA')
  b=Image.open(p).convert('RGBA')
  assert b.size==a.size==(768,900)
  d=ImageChops.difference(a,b)
  err=sum_rgb(d)
  rows.append([n,r['id'],r['absoluteError'],err])
  if n in [165,224,245,252,253,257,313,326,391,407,410,491,495,505,515,518]:
   actual[r['id']]={'before':r['absoluteError'],'after':err}
 def group(lo,hi):
  rr=[r for r in rows if lo<=r[0]<=hi]
  if not rr:return {}
  return dict(frames=len(rr),before=sum(r[2]for r in rr),after=sum(r[3]for r in rr),exact=sum(r[3]==0 for r in rr),worst=max(rr,key=lambda r:r[3])[1:])
 totals={'all':group(0,591),'alert':group(1,141),'summary':group(142,202),'read-enter':group(203,229),'row-fade':group(230,255),'read-still':group(256,313),'mask':group(324,326),'reveal':group(327,337),'burn':group(338,407),'done-exit':group(408,477),'done-enter':group(478,515),'collapse':group(516,591)}
 report={'metric':'Sum of absolute RGBA byte differences. Compare all pixels, no tolerance.', 'candidate':variant,'images':len(rows), 'binarySHA256':sha(base/'lab/temp'/(variant+'.exe')),'sourceSHA256':sha(base/'lab/temp'/(variant+'.rs')), 'timelineSHA256':sha(ref/'timeline.json'), 'originalSamplesSHA256':sha(qa8/'pixels.json'),'stages':totals,'samples':actual}
 print(json.dumps(totals))
 out=base/'lab'/(variant+'.json')
 with out.open('x',encoding='utf8')as q:json.dump(report,q,indent=2)
 with (base/'lab/temp'/(variant+'.rows.json')).open('x')as q:json.dump(rows,q)
for arg in sys.argv[1:]:analyze(arg)
