from math import sqrt
from ctypes import c_float
f=lambda v:c_float(v).value
def mul(p,k):return tuple(f(c*k) for c in p)
def add(p,q):return tuple(f(a+b) for a,b in zip(p,q))
def sub(p,q):return tuple(f(a-b) for a,b in zip(p,q))
def snap(p):return tuple(round(v*256)/256 for v in p)
def cross(a,b):return a[0]*b[1]-a[1]*b[0]
def points(a,b):
 delta=sub(b,a)
 length=f(sqrt(sum(x*x for x in delta)))
 u=mul(delta,f(1/length))
 m=mul(u,.5); n=(u[1],-u[0])
 return [add(a,m),sub(b,m),add(sub(a,m),n),add(add(b,m),n),sub(sub(a,m),n),sub(add(b,m),n)]
def raster(a,b,flip=False,xform=snap):
 pts=[xform(p) for p in points(a,b)]
 tris=[(2,0,4),(0,1,2),(1,3,2),(0,4,5),(0,5,1),(1,5,3)] if not flip else [(0,1,3),(0,3,2),(0,4,5),(0,5,1),(0,2,4),(1,5,3)]
 for ids in tris:
  x,y,z=[pts[i] for i in ids]
  A=cross(sub(y,x),sub(z,x))
  def edge(a,b):
   d,e=sub(b,a)
   if A<0: d,e=-d,-e
   return -e,d,e*a[0]-d*a[1],e<0 or (e==0 and d>0)
  eq=[edge(k,l) for k,l in [(y,z),(z,x),(x,y)]]
  for j in range(int(min(x[1],y[1],z[1])),int(max(x[1],y[1],z[1]))+1):
   for i in range(int(min(x[0],y[0],z[0])),int(max(x[0],y[0],z[0]))+1):
    weights=[(a*(i+.5)+b*(j+.5)+c) for a,b,c,lt in eq]
    if not all(val>0 or (val==0 and e[3]) for val,e in zip(weights,eq)):continue
    yield (i,j),ids,sum(w for w,id in zip(weights,ids) if id<2)/abs(A)
def test(x,y,flip):
 p=(x+3,y+3);q=(x+9,y+9)
 print(x,y,flip,'coordinates',[sub(snap(v),(x,y)) for v in points(p,q)])
 sample=sorted([(i-x,j-y,ids,round(c*223,3)) for (i,j),ids,c in raster(p,q,flip) if abs(i-j-x+y)==1])
 for k in (1,-1): print(' '.join(f'{i}/{j}={c}'for i,j,ids,c in sample if i-j==k))
if __name__=='__main__':
 for x,y in [(532,22),(100,22),(532,534),(508,22),(512,22)]:
  for flip in (False,True):test(x,y,flip)
