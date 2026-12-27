from pathlib import Path
import math,json
from PIL import Image
from collections import Counter
r=Path('evidence/rust-island-refine-20261213/ember')
t=r/'temp'
base=Path('evidence/rust-island-pixel-20261213')
qa=base/'parity/temp/run-2026-12-12T22-12-37-992Z/lab'
ref=base/'parity/temp/lab/reference'
parsed=json.loads((qa/'pixels.json').read_bytes())
profiles={k:Image.frombytes("RGBA",(400,70),(t/(k+'.rgba')).read_bytes()).load() for k in ['more-positive','more-negative','blur','bluralpha','more-alpha']}
count=Counter()
color=Counter()
delta=Counter()
bg=Counter()
areas=Counter()
for i,line in enumerate((t/'initial.txt').read_text().splitlines(),338):
 now,x,top,w,h,b,fh,end=map(float,line.split())
 path=f'{i:04}-burn.png'
 y=math.floor(top+.5)
 old=profiles['more-negative'if y>top else'more-positive'if y<top else'blur']
 strength=profiles['more-alpha'if y<top else'bluralpha'] if y<=top else None
 if y-15>=580 or y+55<=0:continue
 paper=Image.open(t/'dump'/f'base-{int(now)}.png').convert('RGBA').load()
 a=Image.open(ref/path).convert('RGBA').load()
 q=Image.open(qa/path).convert('RGBA').load()
 counts=Counter()
 for j in range(max(y-15,0),min(y+55,580)):
  for ix in range(184,584):
   target=a[ix,j]; actual=q[ix,j]; prev=paper[ix,j]
   if prev[3]<255:continue
   src=old[ix-184,j+15-y]
   alpha=strength[ix-184,j+15-y][3]if strength else src[0]
   sim=tuple(src[k]+(prev[k]*(255-alpha)+127)//255 for k in range(3))+(255,)
   source='black' if prev[:3]==(0,0,0) else 'paper'
   if target!=actual:
    counts['mismatch']+=1;count[source]+=1
    dif=tuple(t-z for t,z in zip(target,actual));delta[dif]+=1
    for k,u in enumerate(dif):
     if u:color[source,k]+=1
   if sim!=target:
    counts['isolated']+=1;count[source+'-iso']+=1
    if source=='black':bg[(y>top,j-y,tuple(t-z for t,z in zip(target,sim)))]+=1
    if source=='paper' and strength:areas[(source,tuple(t-z for t,z in zip(target,sim)))]+=1
 print(i,'neg' if y>top else 'pos',parsed[i]['changed'],counts['mismatch'],counts['isolated'])
print('totals',count,color,delta.most_common(16))
print('black',bg.most_common(8),areas.most_common(8))

