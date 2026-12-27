import fs from 'node:fs';
import assert from 'node:assert/strict';
import {createHash} from 'node:crypto';
import {fileURLToPath} from 'node:url';
import {join} from 'node:path';
const base=fileURLToPath(new URL('.',import.meta.url));
const abs=(...p)=>join(base,...p);
const read=(...p)=>JSON.parse(fs.readFileSync(abs(...p)));
const hash=b=>createHash('sha256').update(b).digest('hex');
const sha=(...p)=>hash(fs.readFileSync(abs(...p)));
const previous=read('RESULTS-26.json');
const before=previous.reference.latestRun,after=process.argv[2];
assert.ok(/^run-[\dTZ-]+$/.test(after)&&before!==after);
const load=id=>read('parity',id+'.json');
const a=load(before),b=load(after);
const record=read('parity','capture.json');
const oldSource=previous.sourceFiles.find(e=>e.path==='native-island/src/blur.rs');
const control=sha('temp','profile26','control.rs'),candidate=sha('..','..','native-island','src','blur.rs');
assert.equal(control,oldSource.sha256);
assert.equal(sha('temp','profile26','candidate.rs'),candidate);
assert.notEqual(control,candidate);
assert.equal(sha('temp','qa26.exe'),a.sha256);
assert.equal(sha('temp','qa27.exe'),b.sha256);
assert.deepEqual(a.summary,b.summary);
assert.deepEqual(a.tracks,b.tracks);
assert.equal(record.tracks.length,8);
const details=[];
for(const {name,timeline,frames} of record.tracks) {
  assert.equal(sha('parity','temp',name,'timeline.json'),timeline);
  const dir=id=>abs('parity','temp',id,name);
  const metrics=file=>[before,after].map(id=>hash(fs.readFileSync(join(dir(id),file))));
  const [geom1,geom2]=metrics('geometry.json'),[px1,px2]=metrics('pixels.json');
  assert.equal(geom1,geom2,name+' geometry');
  assert.equal(px1,px2,name+' pixel metrics');
  const pairs=read('parity','temp',before,name,'pixels.json');
  assert.equal(pairs.length,frames);
  const ordered=createHash('sha256');
  for(const {id} of pairs){
    assert.match(id,/^\d{4}-[a-z0-9-]+$/);
    const [l,r]=[before,after].map(v=>fs.readFileSync(join(dir(v),id+'.png')));
    assert.ok(l.equals(r),name+'/'+id);
    ordered.update(hash(r));
  }
  const series=ordered.digest('hex');
  assert.equal(b.tracks.find(v=>v.name===name).sha256,series);
  details.push({name,frames,series,geometry:geom2,pixels:px2});
}
const total=details.reduce((n,v)=>n+v.frames,0);
assert.equal(total,2354);
const run=read('probes','filter-times.json');
assert.equal(run.total,208);
assert.equal(run.pixels,22779094);
const median=list=>{list.sort((a,b)=>a-b);assert.equal(list.length,4);return (list[1]+list[2])/2};
const timings=run.groups.map(t=>{
  const us=key=>median(t.samples.filter(s=>s.original===key).map(s=>s.us));
  const old=us(true),now=us(false);
  return {name:t.name,count:t.frames,beforeUs:old,afterUs:now,percentReduction:100*(old-now)/old};
});
const result={status:'PASS',scope:'Before / after Rust renderer optimization. All eight tracks, including both disposal effects. No change to the separate Chrome vs Rust verdict.',
 before,after,control,candidate,total,pixels:total*record.viewport.width*record.viewport.height,details,filterBenchmark:{
  scope:'CPU buffer copy and filter only. Prior development captures of synthetic layers, exactly equal premultiplied outputs checked before timing. Independent of desktop resource measurements.',
  harness:sha('probes','filters.rs'),times:sha('probes','filter-times.json'),timings,
 }};
fs.writeFileSync(abs('equivalence27.json'),JSON.stringify(result,null,2)+'\n',{flag:'wx'});
console.log(result.status,total,result.pixels,timings);
