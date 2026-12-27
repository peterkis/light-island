from samples import *
from model import *
from collections import Counter
def compare(i,flip=False,method=0):
 opts=t['tiles'][i]
 b=opts['bg'] or 0
 base=i%32*24+6, i//32*24+6
 im=vals(i,True);diff=[]
 pred=[[b]*24 for _ in range(24)]
 for x,y,xx,yy in opts['segments']:
  o=opts.get('dx',0)
  for (p,q),_,alpha in raster(add((x+o,y),base),add((xx+o,yy),base),flip):
   p=p-base[0]+6;q=q-base[1]+6
   v=pred[q][p];a=alpha*round(opts['w']*255);z=opts['ink']
   if method==0: pix=round(v*(1-a/255)+z*a/255)
   if method==1: pix=round(v*(1-round(a)/255)+z*round(a)/255)
   if method==2: pix=round(v*(1-round(a)/255))+round(z*a/255)
   if method==3: pix=round(v*(1-round(a)/255))+round(z*round(a)/255)
   pred[q][p]=pix
 for j in range(24):
  for k in range(24):
   if pred[j][k]!=im[j][k]:diff.append((k-6,j-6,pred[j][k],im[j][k]))
 return diff
if __name__=='__main__':
 ranges=[(0,35),(35,291),(291,547),(547,803),(803,1059),(1059,1267),(1267,1483)]
 for flip in [False,True]:
  for method in range(4):
   result=[]
   for a,b in ranges:
    diffs=[compare(i,flip,method) for i in range(a,b)]; result.append((sum(len(d) for d in diffs),sum(abs(t-r)for d in diffs for x,y,t,r in d)))
   print(flip,method,result)
