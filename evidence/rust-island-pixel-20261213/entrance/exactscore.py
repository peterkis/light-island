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

prefix = read(temp/'qa14-prefix.json')
source = read(lab/'timeline.json')
assert prefix == dict(source, frames=source['frames'][:314])
samples = {'qa14': temp/'qa14baseline', 'snap': temp/'qa14snap', 'snapAndFocus': temp/'qa14fixed'}
geometry = read(qa/'geometry.json')[:314]
for folder in samples.values():
    assert read(folder/'geometry.json') == geometry
records = []
groups = defaultdict(dict)
for idx, frame in enumerate(prefix['frames']):
    name = frame['id']
    assert pixels[idx]['id'] == name == browser[idx]['id']
    img = name+'.png'
    assert (qa/img).read_bytes() == (samples['qa14']/img).read_bytes(), name
    if not name.endswith('-read'): continue
    path = lab/'reference'/img
    assert sha(path) == browser[idx]['sha256']
    a = Image.open(path).convert('RGBA')
    cache = {}
    row = {'id': name, 'referenceSHA256': sha(path)}
    for variant, folder in samples.items():
        png = folder / img
        digest = sha(png)
        if digest not in cache:
            b = Image.open(png).convert('RGBA')
            metrics = compare(a, b)
            diff = ImageChops.difference(a,b)
            areas = {'left':(0,0,200,a.height),'right':(568,0,768,a.height),'top':(200,89,568,102),'bottom':(200,510,568,521),'header':(200,0,568,89),'cards':(200,102,568,510),'footer':(200,521,568,a.height)}
            for label, box in areas.items():
                metrics[label] = int(sum(ImageStat.Stat(diff.crop(box)).sum))
            assert sum(metrics[label] for label in areas) == metrics['absoluteError']
            cache[digest] = metrics
        m = cache[digest]
        if variant == 'qa14':
            assert all(m[k] == pixels[idx][k] for k in ('changed','absoluteError'))
        row[variant] = dict(m, sha256=digest)
        for key in ('read', '0214-0225' if 214 <= idx <= 225 else 'otherRead'):
            group = groups[key].setdefault(variant, defaultdict(int))
            group['frames'] += 1
            for k,v in m.items():group[k] += v
    records.append(row)
for k,v in groups.items():print(k, *[f"{name}: {dict(x)}" for name,x in v.items()],flush=True)
assert len(records)==111
report = dict(referenceSHA256=sha(lab/'browser.json'), timelineSHA256=sha(lab/'timeline.json'), qa14SHA256=sha(qa/'pixels.json'), probeSHA256=sha(temp/'qa14probe.exe'), identicalPrefixPngCount=len(geometry), groups=groups, frames=records)
with (root/'qa14-read-trial.json').open('x', encoding='utf8') as f:json.dump(report, f, indent=2)

