import hashlib,json,sys,subprocess
from pathlib import Path
from PIL import Image
from collections import Counter
from math import floor
base=Path('../../rust-island-pixel-20261213/parity/temp')
run=base/'run-2026-12-12T22-12-37-992Z'
def sha(p):return hashlib.sha256(p.read_bytes()).hexdigest()
def measures(a,b):
 d=[abs(x-y) for x,y in zip(a,b)]
 return [len(d)-d.count(0),sum(d),max(d)]
def crop(img,x,y,side=12,bg=36):
 return img.crop((x,y,x+side,y+side)).getchannel('A' if bg is None else 'R').tobytes()
def numeric(a): return str(a if a is not None else -1)
def probe(tag,items):
 out=bytearray()
 for name,x,y,side,w,ink,bg,seg,orig in items:
  nums=[x,y,side,w,ink,bg]+[q for s in seg for q in s]
  out.extend((' '.join(map(numeric,nums))+'\n').encode('ascii'))
 p=subprocess.run([str(Path('temp')/tag/'probe.exe')],input=out,capture_output=True,check=True)
 assert len(p.stdout)==sum(k[3]**2 for k in items)
 i=0
 for name,x,y,side,w,ink,bg,seg,orig in items:
  yield p.stdout[i:i+side**2]
  i+=side**2
def synthetic():
 r=Path('raw')
 info=json.loads((r/'tiles.json').read_text())
 im=Image.open(r/'tiles.png')
 for i,d in enumerate(info['tiles']):
  label=next(name for mx,name in [(35,'flow'),(291,'background'),(547,'source'),(803,'width'),(1059,'subpixel'),(1267,'length'),(1483,'angle')] if i<mx)
  x=i%32*24+6; y=i//32*24+6
  seg=[[xx+d.get('dx',0),yy,X+d.get('dx',0),Y]for xx,yy,X,Y in d['segments']]
  yield label,x,y,24,d['w'],d['ink'],d['bg'],seg,crop(im,x-6,y-6,24,d['bg'])
 for name in ['x','line','slash','other','alpha','zero','opacity']:
  img=Image.open(r/(name+'.png')); info=json.loads((r/(name+'.json')).read_text())
  for x,y in info['coords']:
   label=('grid.' if y<450 else 'deep.')+name
   yield label,x,y,12,info['w']/2,info['ink'],info['bg'],info['segments'],crop(img,x,y,12,info['bg'])
def actual():
 for file in base.glob('*/browser.json'):
  s=file.parent.name
  for frame in json.loads(file.read_text(encoding='utf8')):
   for icon in frame.get('boxes',[]) or []:
    if icon['class']!='lucide lucide-x':continue
    x,y=[floor(icon[t]+.5)for t in ['x','y']]
    svg=[[9,3,3,9],[3,3,9,9]]
    q=frame['id']+'.png'
    image=file.parent/'reference'/q
    assert sha(image)==frame['sha256']
    a=Image.open(image)
    orig=crop(a,x,y)
    before=crop(Image.open(run/s/q),x,y)
    if max(orig)==0: kind='invisible'
    elif frame['id'].endswith('dismiss'):kind='outgoing'
    else: kind='visible'
    if s=='swipe':
     sub=icon['x']-x
     svg=[[xx+sub,yy,X+sub,Y]for xx,yy,X,Y in svg]
    yield (kind,x,y,12,.875,255,36,svg,orig),dict(track=s,frame=frame['id'],className=kind,svgXY=[icon['x'],icon['y']],qa17=measures(orig,before),sha=sha(image))
def summary(obs):
 return dict(cases=len(obs),changed=sum(d[0] for d in obs),absolute=sum(d[1] for d in obs),max=max(d[2] for d in obs),exact=sum(d[0]==0 for d in obs))
def main(tag):
 qa=list(actual())
 active=[d[0] for d in qa if d[0][0]=='visible']
 items=active+list(synthetic())
 print('cases',len(items))
 for variant in ('before',tag):
  grouped={}
  qa_it=iter(rec for k,rec in qa if k[0]=='visible')
  for k,d in zip(items,probe(variant,items)):
   label=k[0]
   error=measures(k[-1],d)
   grouped.setdefault(label,[]).append(error)
   if label=='visible':next(qa_it)[variant]=error
  if variant=='before': report={label:{'before':summary(ob)} for label,ob in grouped.items()}
  else:
   for n,obs in grouped.items(): report[n][variant]=summary(obs)
 for n,rec in report.items():
  def f(t): return (rec[t]['changed'],rec[t]['absolute'],rec[t]['max'],rec[t]['exact'])
  print(n,rec[tag]['cases'],f('before'),f(tag))
 for k,v in qa:
  if k[0]=='visible' and v[tag][0]: print('delta',v)
 result=dict(variant=tag,hashes={v:sha(Path('temp')/v/'strokes.rs') for v in ['before',tag]},qa17=[v for k,v in qa],metrics=report)
 with open(tag+'.json','x') as out: json.dump(result,out,indent=2)
if __name__=='__main__': main(sys.argv[1])
