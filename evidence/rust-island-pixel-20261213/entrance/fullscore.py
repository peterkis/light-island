from PIL import Image, ImageChops, ImageStat
import json, hashlib
from pathlib import Path
from collections import defaultdict

root = Path(__file__).parent
lab = root.parent / 'parity/temp/lab'
qa = root.parent / 'parity/temp/run-2026-12-12T21-48-03-642Z/lab'
temp = root / 'temp'
def read(p): return json.loads(p.read_bytes())
def sha(p): return hashlib.sha256(p.read_bytes()).hexdigest()
def compare(a, b):
    assert a.size == b.size
    d = ImageChops.difference(a, b)
    r, g, b, alpha = d.split()
    maximum = ImageChops.lighter(ImageChops.lighter(r, g), ImageChops.lighter(b, alpha))
    return {'changed': a.width*a.height - maximum.histogram()[0], 'absoluteError': int(sum(ImageStat.Stat(d).sum))}

timeline = read(lab/'timeline.json')['frames']
browser = read(lab/'browser.json')
pixels = read(qa/'pixels.json')
assert len(timeline) == len(browser) == len(pixels)
samples = {'qa14': qa, 'baseline': temp/'lab-baseline', 'snap': temp/'lab-snap', 'snapAndFocus': temp/'lab-both'}
records = []
groups = defaultdict(dict)
for idx, (frame, meta, prev) in enumerate(zip(timeline,browser,pixels,strict=True)):
    name = frame['id']
    assert prev['id'] == name
    img = name+'.png'
    path = lab/'reference'/img
    assert sha(path) == meta['sha256']
    a = Image.open(path).convert('RGBA')
    cache = {}
    row = {'id': name}
    for variant, folder in samples.items():
        png = folder / img
        digest = sha(png)
        if digest not in cache: cache[digest] = compare(a, Image.open(png).convert('RGBA'))
        m = cache[digest]
        if variant == 'qa14':
            assert m == {k:prev[k] for k in m}
        row[variant] = m
        for key in ('all',name[5:],*(['0214-0225'] if 214 <= idx <= 225 else [])):
            group = groups[key].setdefault(variant, defaultdict(int))
            group['frames'] += 1
            for k,v in m.items():group[k] += v
    records.append(row)

for k,v in groups.items():print(k, *[f"{name}: {x['changed']}/{x['absoluteError']}" for name,x in v.items()],flush=True)
report = dict(referenceSHA256=sha(lab/'browser.json'), timelineSHA256=sha(lab/'timeline.json'), qa14SHA256=sha(qa/'pixels.json'), probes={x:sha(temp/(x+'.exe')) for x in ('sample','focus2')}, groups=groups, frames=records)
with (root/'lab-trial.json').open('x', encoding='utf8') as f:json.dump(report, f, indent=2)

