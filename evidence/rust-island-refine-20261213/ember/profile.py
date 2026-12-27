from pathlib import Path
from collections import Counter
from PIL import Image
import math,json
r=Path('evidence/rust-island-refine-20261213/ember')
t=r/'temp'
base=Path('evidence/rust-island-pixel-20261213')
raw=base/'ember/temp'
def dither(x,y):
 n=sum((2*((y>>i)&1)+((x>>i)&1))*(4**(2-i))for i in range(3))
 return round((n+.5)*255/64)/255-.5
def heat(x,y):
 t=1-(y+.5)/40
 a=min(1,max(0,t/.45 if t<.45 else (.62-t)/.17))*230
 b=min(1,max(0,(t-.45)/.17 if t<.62 else (1-t)/.38))*140
 q=lambda z:round(min(z+dither(x,y),a+b))
 return [q(a+b),q((a*159+b*69)/255),q((a*10+b*58)/255)]

import statistics
def bilerp(fn,x,y):
 i=math.floor(x);j=math.floor(y)
 dx=round(256*(x-i))/256;dy=round(256*(y-j))/256
 return (1-dy)*((1-dx)*fn(i,j)+dx*fn(i+1,j))+dy*((1-dx)*fn(i,j+1)+dx*fn(i+1,j+1))
for name,dy,l in [('blur',0,1),('more-positive',-.4,1),('more-negative',.4,2)]:
 target=Image.frombytes('RGBA',(400,70),(t/(name+'.rgba')).read_bytes())
 for c in (0,1,2):
  raw={(x,y):heat(x+1,y)[c]for x in range(8)for y in range(40)}
  def get(x,y):
   if not 0<=y<40:return 0
   orig=dither(x+1,y);new=dither(x+1,y+l)
   globals()['dither']=lambda a,b: new
   value=heat(x,y)[c]
   globals()['dither']=dith
   return value
  dith=dither
  raw={(x,y):get(x,y) for x in range(8)for y in range(40)}
  src=lambda x,y:raw.get((x%8,y),0)
  down={(x,y):round(bilerp(src,(x+.5)/.8-.5,(y+.5-dy)/.8-.5))for x in range(32)for y in range(-2,34)}
  k=[math.exp(-.5*(i/4)**2)for i in range(-12,13)]
  k=[v/sum(k)for v in k]
  hor={(x,y):round(sum(w*down[(x+j-12)%32,y]for j,w in enumerate(k)))for x,y in down}
  vert={(x,y):round(sum(w*hor.get((x,y+j-12),0) for j,w in enumerate(k)))for x in range(32)for y in range(-14,48)}
  fetch=lambda x,y:vert.get((x%32,y),0)
  avg=lambda seq:sum(seq)/len(seq)
  print(name,c, 'sum',*[round(sum(vals)/s,2)for vals,s in [(raw.values(),8),(down.values(),32*.8),(hor.values(),32*.8),(vert.values(),32*.8),([target.getpixel((x,y))[c]for x in range(40,80)for y in range(70)],40)]])
  edits=[]
  for y in range(-15,55):
   pred=[bilerp(fetch,(x+.5)*.8-.5,(y+.5)*.8+dy-.5)for x in range(40)]
   tar=[target.getpixel((x+40,y+15))[c]for x in range(40)]
   if any(round(p)!=a for p,a in zip(pred,tar)):
    edits.append((y,round(avg(pred),3),round(avg(tar),3)))
  print(edits)

