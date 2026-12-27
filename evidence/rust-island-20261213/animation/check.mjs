// Run with the capture directory, a run's per-track geometry directory and a new report path.
import {readFileSync, writeFileSync} from 'node:fs';
import {join} from 'node:path';
import {createHash} from 'node:crypto';
import assert from 'node:assert/strict';

const [base, candidate, output] = process.argv.slice(2);
const load = file => JSON.parse(readFileSync(file,'utf8'));
const hash = file => createHash('sha256').update(readFileSync(file)).digest('hex');
const capture = load(join(base,'capture.json'));
const fields = ['width','height','velocityX','velocityY','x','top','opacity','scale','y',
  'blur','hostOpacity','satelliteProgress','neck','surface','settled','reduced'];
const report = {
  scope: 'Virtual-clock geometry and transitions. No raster, text, child effects, DWM or device claims.',
  source: capture.commit, chrome: capture.chrome, viewport:capture.viewport,
  precision: 'Numeric properties compared to 4 decimal places, x and top within 0.00005 DIP due to DOMRect float32. Other properties exact.',
  command: ['node', ...process.argv.slice(1)].join(' '),
  inputs: Object.fromEntries(['native-island/src/motion.rs','native-island/src/motion/geometry.rs',
    'native-island/src/motion/easing.rs',join(base,'capture.json')].map(p=>[p,hash(p)])),
  fields, frames:0, mismatched:0, tracks:[]
};
for (const {name,frames,timeline} of capture.tracks) {
  const source = join(base,'temp',name);
  assert.equal(hash(join(source,'timeline.json')), timeline);
  const aPath = join(source,'browser.json');
  const bPath = join(candidate,name,'geometry.json');
  const a = load(aPath), b = load(bPath);
  assert.equal(a.length,frames); assert.equal(b.length,frames);
  const track = {name,frames,browserSHA256:hash(aPath),geometrySHA256:hash(bPath),mismatches:[]};
  for (const [i,ref] of a.entries()) {
    const {id,frame,origin} = b[i];
    assert.equal(id,ref.id);
    const g = frame.shape;
    const x = Math.floor((capture.viewport.width*64-Math.floor(g.width*64))/2)/64 + g.shift;
    const pairs = [
      [ref.width,g.width],[ref.height,g.height],[ref.velocityX,frame.velocity_x],[ref.velocityY,frame.velocity_y],
      [ref.x,origin?.[0]??x],[ref.top,origin?.[1]??g.top],[ref.opacity,frame.content.opacity],
      [ref.scale,frame.content.scale],[ref.y,frame.content.y],
      [ref.filter==='none'?0:parseFloat(ref.filter.slice(5)),frame.content.blur],
      [ref.effects.hostOpacity,frame.opacity],[ref.effects.satellite.target,g.satellite],
      [ref.neck,g.neck && g.satellite>0.02 && g.satellite<0.98],
      [ref.presented,frame.surface==='lab-alert'?'alert':frame.surface],
      [ref.phase==='settled',frame.settled],[ref.reduced,frame.reduced],
    ];
    assert.equal(fields.length,pairs.length);
    const diff = {};
    for(const [j,[browser,rust]] of pairs.entries()) {
      const field = fields[j];
      let same = browser === rust;
      if (typeof browser === 'number') {
        assert.ok(Number.isFinite(browser)&&Number.isFinite(rust));
        same = field==='x'||field==='top' ? Math.abs(browser-rust)<=0.00005 :
          Number(browser.toFixed(4))===Number(rust.toFixed(4));
      }
      if (!same) diff[field]={browser,rust};
    }
    if (Object.keys(diff).length) track.mismatches.push({id,diff});
  }
  report.frames+=frames;
  report.mismatched+=track.mismatches.length;
  report.tracks.push(track);
}
report.status = report.mismatched===0 ? 'PASS' : 'RED';
writeFileSync(output,JSON.stringify(report,null,2)+'\n',{flag:'wx'});
console.log(report.status,report.frames,report.mismatched);
if(report.mismatched) process.exitCode=1;
