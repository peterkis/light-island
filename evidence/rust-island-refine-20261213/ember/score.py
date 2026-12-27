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
    assert a.size == b.size == (768,900)
    diff = ImageChops.difference(a,b)
    r,g,b,a = diff.split()
    peak = ImageChops.lighter(ImageChops.lighter(r,g),ImageChops.lighter(b,a))
    h = peak.histogram()
    return dict(changed=sum(h[1:]), one=h[1], absoluteError=int(sum(ImageStat.Stat(diff).sum)), maxDelta=peak.getextrema()[1])
def counts(rows,key):
    return {m: (max if m=='maxDelta' else sum)(x[key][m] for x in rows) for m in rows[0][key]}
def evaluate(variant):
    assert read(t/variant/'geometry.json') == geometry
    items = []
    for step,meta,prev in zip(timeline['frames'],manifest,metrics,strict=True):
        name = step['id']
        if not name.endswith('-burn'): continue
        assert name == meta['id'] == prev['id'] and not step.get('reduced')
        n = name+'.png'
        original = ref/'reference'/n
        assert sha(original) == meta['sha256']
        assert (qa/n).read_bytes() == (t/'control'/n).read_bytes()
        a = Image.open(original).convert('RGBA')
        old = score(a,Image.open(qa/n).convert('RGBA'))
        assert all(old[k]==prev[k] for k in ('changed','absoluteError','maxDelta'))
        new = score(a,Image.open(t/variant/n).convert('RGBA'))
        items.append(dict(id=name,referenceSHA256=sha(original),qa17SHA256=sha(qa/n),candidateSHA256=sha(t/variant/n),qa17=old,candidate=new))
    assert len(items) == 70
    totals = {key:counts(items,key) for key in ['qa17','candidate']}
    bad = {k:[x['id'] for x in items if x['candidate'][k]>x['qa17'][k]] for k in ('changed','absoluteError','maxDelta')}
    report = dict(run=run, variant=variant, timelineSHA256=sha(ref/'timeline.json'), referenceRecordSHA256=sha(ref/'browser.json'), controlSHA256=sha(t/'control.exe'), variantSHA256=sha(t/(variant+'.exe')), originalSourceSHA256=sha(t/'raw-lab.rs'), baselineIdenticalPNGs=len(items), identicalGeometry=True, totals=totals,increases=bad,frames=items)
    print(variant,totals,bad,flush=True)
    with (r/(variant+'-scores.json')).open('x',encoding='utf8') as f:json.dump(report,f,indent=2)
for variant in sys.argv[1:]: evaluate(variant)

