from PIL import Image
import json
im = Image.open('raw/tiles.png')
t=json.load(open('raw/tiles.json'))
def vals(i,full=False):
 x=i%32*24+6
 y=i//32*24+6
 return [[im.getpixel((x+u,y+v))[-1 if t['tiles'][i]['bg']==None else 0] for u in range(-6 if full else 0,18 if full else 12)] for v in range(-6 if full else 0,18 if full else 12)]
def disp(i):
 print(i,t['tiles'][i])
 for row in vals(i)[2:10]: print(' '.join(f'{p:3}' if p!=(t['tiles'][i]['bg'] or 0) else ' . ' for p in row[2:10]))
def sides(i):
 v=vals(i)
 return [[v[y+1][y] for y in range(2,9)],[v[y][y+1] for y in range(2,9)], [v[y][y] for y in range(3,9)]]
