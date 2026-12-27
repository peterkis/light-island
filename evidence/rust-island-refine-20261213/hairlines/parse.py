from PIL import Image
from collections import Counter
import json
def parse(name):
 info=json.load(open('raw/'+name+'.json'))
 img=Image.open('raw/'+name+'.png')
 data=img.load()
 c=-1 if info['bg']==None else 0
 return {(x,y): tuple(tuple(data[x+i,y+j][c] for i in range(12)) for j in range(12)) for x,y in info['coords']}
def matrix(name):
 samples=parse(name)
 types=Counter(samples.values())
 letters={s:chr(65+i) for i,(s,m) in enumerate(types.most_common())}
 print(name,len(types),', '.join(str((letters[s],m)) for s,m in types.most_common(10)))
 for s,m in types.most_common(8):
  print(letters[s],''.join(str(s[t+1][t])+' ' for t in range(2,9)), ''.join(str(s[t][t+1])+' ' for t in range(2,9)))
 if name in ['line','x','alpha','other']:
  for row in range(0,888,16):
   print(row+6,''.join(letters[s]for (x,y),s in samples.items() if y==row+6))
 return samples
