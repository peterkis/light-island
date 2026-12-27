// node evidence/rust-island-pixel-20261213/histogram.mjs <parity-root> <run-id>
// Read only the two PNG streams and their manifests. No renderer, browser
// session, derived heat map, cropping or resampling is involved.
import assert from 'node:assert/strict';
import {createHash} from 'node:crypto';
import {existsSync,readFileSync,writeFileSync} from 'node:fs';
import {createRequire} from 'node:module';
import {join} from 'node:path';

const {PNG}=createRequire(import.meta.url)('playwright-core/lib/utilsBundle');
const [root,run,...extra]=process.argv.slice(2);
assert.ok(root && /^run-[\dTZ-]+$/.test(run) && !extra.length,
  'Expected <parity-root> <run-id>');
const output=join(root,run+'-histogram.json');
assert.ok(!existsSync(output),'Refusing to overwrite '+output);
const hash=bytes=>createHash('sha256').update(bytes).digest('hex');
const load=file=>JSON.parse(readFileSync(file,'utf8'));
const reference=readFileSync(join(root,'capture.json'));
const comparison=readFileSync(join(root,run+'.json'));
const capture=JSON.parse(reference), result=JSON.parse(comparison);
assert.equal(result.run,run);
assert.ok(result.tracks.length>0);
assert.equal(new Set(result.tracks.map(t=>t.name)).size,result.tracks.length);

// Match the capture and compare manifests: SHA256 of the ordered, concatenated
// hex digests. Even a repeated PNG is read, hashed and measured on every frame.
function stream(folder) {
  const digest=createHash('sha256');
  let previous,image;
  return {
    frame(id,expectedHash) {
      const bytes=readFileSync(join(folder,id+'.png'));
      const current=hash(bytes);
      if (expectedHash!==undefined) assert.equal(current,expectedHash,id+' PNG hash');
      digest.update(current);
      if (current!==previous) {
        image=PNG.sync.read(bytes);
        assert.equal(image.width,capture.viewport.width,id+' width');
        assert.equal(image.height,capture.viewport.height,id+' height');
        assert.equal(image.data.length,image.width*image.height*4,id+' RGBA length');
        previous=current;
      }
      return image.data;
    },
    verify(expectedHash) {
      const actual=digest.digest('hex');
      assert.equal(actual,expectedHash,folder+' ordered PNG hash');
      return actual;
    },
  };
}

const bins=()=>Object.fromEntries(Array.from({length:255},(_,i)=>[i+1,0]));
function stats() {
  return {frames:0,exact:0,changed:0,visible:0,absoluteError:0,maxDelta:0,
    histogram:bins(),absoluteErrorByDelta:bins()};
}
function measure(a,b) {
  const frame=stats();
  frame.frames=1;
  for (let i=0;i<a.length;i+=4) {
    if (a[i+3] || b[i+3]) frame.visible++;
    if (a[i]===b[i] && a[i+1]===b[i+1] && a[i+2]===b[i+2] && a[i+3]===b[i+3]) continue;
    const dr=Math.abs(a[i]-b[i]),dg=Math.abs(a[i+1]-b[i+1]);
    const db=Math.abs(a[i+2]-b[i+2]),da=Math.abs(a[i+3]-b[i+3]);
    const delta=Math.max(dr,dg,db,da),error=dr+dg+db+da;
    frame.histogram[delta]++;
    frame.absoluteErrorByDelta[delta]+=error;
    frame.changed++;
    frame.absoluteError+=error;
    frame.maxDelta=Math.max(frame.maxDelta,delta);
  }
  frame.exact=Number(frame.changed===0);
  return frame;
}
const sums=['frames','exact','changed','visible','absoluteError'];
function add(total,part) {
  for (const field of sums) total[field]+=part[field];
  total.maxDelta=Math.max(total.maxDelta,part.maxDelta);
  for (let i=1;i<=255;i++) {
    total.histogram[i]+=part.histogram[i];
    total.absoluteErrorByDelta[i]+=part.absoluteErrorByDelta[i];
  }
}
function verify(total,expected,label) {
  for (const field of [...sums,'maxDelta']) assert.equal(total[field],expected[field],label+' '+field);
  const count=b=>Object.values(b).reduce((a,n)=>a+n,0);
  assert.equal(count(total.histogram),total.changed,label+' histogram sum');
  assert.equal(count(total.absoluteErrorByDelta),total.absoluteError,label+' absolute error sum');
}

const summary=stats(),tracks=[];
let reducedBurn=null;
for (const track of result.tracks) {
  const {name}=track;
  assert.match(name,/^[a-z0-9-]+$/);
  const source=capture.tracks.find(t=>t.name===name);
  assert.ok(source && source.frames>0,name+' missing reference');
  const original=join(root,'temp',name),candidate=join(root,'temp',run,name);
  const timeline=readFileSync(join(original,'timeline.json'));
  assert.equal(hash(timeline),source.timeline,name+' timeline hash');
  const inputs=JSON.parse(timeline).frames;
  const browser=load(join(original,'browser.json')),pixels=load(join(candidate,'pixels.json'));
  for (const rows of [inputs,browser,pixels]) assert.equal(rows.length,source.frames,name+' frame count');
  const left=stream(join(original,'reference')),right=stream(candidate);
  const total=stats();
  if (name==='reduced') reducedBurn={ids:[],...stats()};
  for (const [i,{id,now,sha256}] of browser.entries()) {
    assert.match(id,/^\d{4}-[a-z0-9-]+$/);
    assert.match(sha256,/^[a-f0-9]{64}$/);
    assert.equal(Number(id.slice(0,4)),i,name+' sequence');
    for (const sample of [inputs[i],pixels[i]]) {
      assert.equal(sample.id,id,name+' frame ID');
      assert.equal(sample.now,now,name+' timestamp');
    }
    const frame=measure(left.frame(id,sha256),right.frame(id));
    verify(frame,{...pixels[i],frames:1,exact:Number(!pixels[i].changed)},name+'/'+id);
    add(total,frame);
    if (name==='reduced' && id.slice(5)==='burn') {
      assert.ok(inputs[i].reduced && inputs[i].lab==='burn',id+' reduced burn input');
      reducedBurn.ids.push(id);
      add(reducedBurn,frame);
    }
  }
  verify(total,track,name);
  if (name==='reduced') verify(reducedBurn,track.steps.find(s=>s.label==='burn'),'reduced/burn');
  tracks.push({name,referenceSHA256:left.verify(source.reference),
    candidateSHA256:right.verify(track.sha256),...total});
  add(summary,total);
  console.log(name,total.frames,total.changed,total.visible,total.absoluteError);
}
verify(summary,result.summary,'summary');
const report={run,exe:result.exe,rendererSHA256:result.sha256,
  captureSHA256:hash(reference),comparisonSHA256:hash(comparison),viewport:capture.viewport,
  metric:'Every unpremultiplied RGBA byte in the original full PNG canvas. Each changed pixel contributes to one histogram bin, max(abs(dR),abs(dG),abs(dB),abs(dA)), from 1 to 255. Absolute error sums all four channel differences. Visible counts the union of nonzero alpha. Reduced burn is included in both its track and the summary.',
  summary,tracks,reducedBurn};
writeFileSync(output,JSON.stringify(report,null,2)+'\n',{flag:'wx'});
console.log(output,summary.frames,summary.changed,summary.visible,summary.absoluteError);
