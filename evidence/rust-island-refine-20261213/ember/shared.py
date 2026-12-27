from pathlib import Path
from PIL import Image, ImageChops, ImageStat
from collections import Counter
import json, hashlib, sys
r = Path(__file__).parent
t = r / 'temp'
parity = r.parent.parent / 'rust-island-pixel-20261213/parity/temp'
run = 'run-2026-12-12T22-12-37-992Z'
qa = parity / run / 'lab'
ref = parity / 'lab'
read = lambda p: json.loads(p.read_bytes())
sha = lambda p: hashlib.sha256(p.read_bytes()).hexdigest()
geometry = read(qa/'geometry.json')
timeline = read(ref/'timeline.json')
manifest = read(ref/'browser.json')
metrics = read(qa/'pixels.json')
assert read(t/'control/geometry.json') == geometry
def score(a,b):
    assert a.size == b.size 
    diff = ImageChops.difference(a,b)
    r,g,b,a = diff.split()
    peak = ImageChops.lighter(ImageChops.lighter(r,g),ImageChops.lighter(b,a))
    h = peak.histogram()
    return dict(changed=sum(h[1:]), one=h[1], absoluteError=int(sum(ImageStat.Stat(diff).sum)), maxDelta=peak.getextrema()[1])
def counts(rows,key):
    return {m: (max if m=='maxDelta' else sum)(x[key][m] for x in rows) for m in rows[0][key]}

from collections import defaultdict
out = {}
for runpath in sorted((t/'shared').iterdir()):
    track = runpath.name
    original = parity / track
    baseline = parity / run / track
    geo = read(baseline/'geometry.json')
    assert read(runpath/'geometry.json') == geo
    frames = []
    for shape, meta, previous in zip(geo,read(original/'browser.json'),read(baseline/'pixels.json'),strict=True):
        name = shape['id']
        assert name == meta['id'] == previous['id']
        if shape['frame']['content']['blur'] <= 2/3 or name.endswith('-burn'): continue
        n=name+'.png'
        path=original/'reference'/n
        assert sha(path)==meta['sha256']
        a=Image.open(path).convert('RGBA')
        before=Image.open(baseline/n).convert('RGBA')
        after=Image.open(runpath/n).convert('RGBA')
        old=score(a,before)
        assert all(old[k]==previous[k]for k in ('changed','absoluteError','maxDelta'))
        new=score(a,after)
        frames.append(dict(id=name,blur=shape['frame']['content']['blur'],qa17=old,candidate=new))
    totals={key:counts(frames,key)for key in ('qa17','candidate')}
    bad={k:sum(x['candidate'][k]>x['qa17'][k]for x in frames)for k in ('changed','absoluteError','maxDelta')}
    print(track,len(frames),totals,bad,flush=True)
    out[track]=dict(totals=totals,worse=bad,frames=frames)
with (r/'shared-scores.json').open('x',encoding='utf8')as f:json.dump(out,f,indent=2)

