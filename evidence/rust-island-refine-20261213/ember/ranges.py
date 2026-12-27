from pathlib import Path
import json,math
from PIL import Image
from collections import Counter
r=Path('evidence/rust-island-refine-20261213/ember')
t=r/'temp'
base=Path('evidence/rust-island-pixel-20261213/parity/temp')
ref=base/'lab/reference'
data=(t/'initial.txt').read_text().splitlines()
for i in [362,363,364,365,366,371,372,373,374,375,376,377,378,391,392,400,403]:
 n=f'{i:04}-burn.png'
 line=data[i-338].split()
 top=float(line[2]);y=math.floor(top+.5)
 im=Image.open(ref/n).convert('RGBA').load()
 probe=Image.open(t/'halfdown'/n).convert('RGBA').load()
 b=Image.open(t/'dump'/('base-'+line[0]+'.png')).convert('RGBA').load()
 result=[]
 for yy in range(max(0,y-15),min(580,y+55)):
  d=Counter(im[x,yy][c]-probe[x,yy][c]for x in range(216,560)for c in range(3)if im[x,yy][c]!=probe[x,yy][c])
  if sum(d.values())>220:result.append((yy-y,d.most_common(1)[0][0],sum(d.values())//344))
 print(i,top,result,flush=True)

