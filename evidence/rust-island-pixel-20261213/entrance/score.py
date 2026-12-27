from PIL import Image,ImageStat,ImageChops
from pathlib import Path
import json,sys,hashlib
root=Path(__file__).parent
sample=root/'temp'
d=root.parent/'parity/temp'
qa=d/'run-2026-12-12T21-48-03-642Z/lab'
reference=d/'lab'
rows=json.loads((qa/'pixels.json').read_bytes())
frames=json.loads((sample/'reading.json').read_bytes())['frames']
timing=json.loads((reference/'browser.json').read_bytes())
def sha(p): return hashlib.sha256(p.read_bytes()).hexdigest()
areas={'left':(0,0,200,580),'right':(568,0,768,580),'top':(200,89,568,102),'bottom':(200,510,568,521),'header':(200,0,568,89),'cards':(200,102,568,510),'footer':(200,521,568,580)}
def metrics(a,b):
 diff=ImageChops.difference(a,b)
 r,g,b1,a1=diff.split()
 mask=ImageChops.lighter(ImageChops.lighter(r,g),ImageChops.lighter(b1,a1))
 changed=a.width*a.height-mask.histogram()[0]
 return dict(changed=changed,absoluteError=int(sum(ImageStat.Stat(diff).sum)),**{label:int(sum(ImageStat.Stat(diff.crop(bounds)).sum))for label,bounds in areas.items()})
def run(variant):
 values=[]
 for frame in frames:
  i=int(frame['id'][:4])
  n=frame['id']+'.png'
  p=reference/'reference'/n
  assert sha(p)==timing[i]['sha256']
  a=Image.open(p).convert('RGBA')
  b=Image.open((qa if variant=='qa14' else sample/variant)/n).convert('RGBA')
  m=metrics(a,b)
  values.append((i,m))
  if variant=='qa14':
   
   assert rows[i]['changed']==m['changed'] and rows[i]['absoluteError']==m['absoluteError'],(n,rows[i],m)
 def group(lo,hi):return {k:sum(x[k]for i,x in values if lo<=i<=hi)for k in values[0][1]}
 totals=dict(all=group(203,259),entrance=group(214,225),before=group(203,213),after=group(226,259))
 print(variant,totals['all'],totals['entrance'],flush=True)
 report=dict(candidate=variant,captureSHA256=sha(reference/'browser.json'),baseMetricsSHA256=sha(qa/'pixels.json'),timelineSHA256=sha(sample/'reading.json'),totals=totals,values=values)
 with (sample/(variant+'-scores.json')).open('x')as f:json.dump(report,f,indent=2)
for var in sys.argv[1:]:run(var)
