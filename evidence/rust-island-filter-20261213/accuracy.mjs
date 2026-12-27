// Compare the new renderer to the original fixed reference, and attribute
// per-frame changes without reducing the required set when Chrome varied.
import fs from 'node:fs';
import assert from 'node:assert/strict';
import {createHash} from 'node:crypto';
import {createRequire} from 'node:module';
import {fileURLToPath} from 'node:url';
import {join} from 'node:path';
import {difference} from '../../scripts/rust-parity/compare.mjs';
import {isDisposal} from '../../scripts/rust-parity/scope.mjs';
const {PNG}=createRequire(import.meta.url)('playwright-core/lib/utilsBundle');
const root=fileURLToPath(new URL('.',import.meta.url));
const load=rel=>JSON.parse(fs.readFileSync(join(root,rel+'.json')));
const sha=rel=>createHash('sha256').update(fs.readFileSync(join(root,rel))).digest('hex');
const run=process.argv[2],previous=load('../rust-island-compositor-20261213/RESULTS-25').reference.latestRun;
assert.match(run,/^run-[\dTZ-]+$/);
const path='parity/'+run;
const scope=load(path+'-scope'),hist=load(path+'-histogram'),motion=load(path+'-motion');
const old=load('parity/'+previous+'-scope');
const repeat=load('../rust-island-raster-20261213/replica/summary');
const control=load('../rust-island-raster-20261213/repeat/summary');
const report=load(path),raw=sha(path+'.json');
assert.equal(scope.comparisonSha256,raw);
assert.equal(hist.comparisonSHA256,raw);
assert.equal(motion.frames,scope.raw.frames);
assert.equal(motion.mismatched,0);
assert.deepEqual(repeat.eolOnly,[]);
for(const check of [repeat,control]) assert.equal(check.hashes[0],hist.captureSHA256);
const histogram={...hist.summary.histogram};
const counts=()=>({frames:0,exact:0,visible:0,changed:0,absoluteError:0,alpha:0,rgb:0});
const all=counts(),stable=counts(),variable=counts(),effect=counts();
const totals=(dst,r)=>{
  dst.frames++;dst.exact+=Number(!r.changed);
  for(const key of ['visible','changed','absoluteError','alpha','rgb'])dst[key]+=r[key];
};
const regressions=[],gains=[],losses=[],rows=[];
const output=(r,name)=>({name,id:r.id,changed:r.changed,absoluteError:r.absoluteError,maxDelta:r.maxDelta});
for(const {name} of report.tracks){
  const earlier=load('parity/temp/'+previous+'/'+name+'/pixels');
  const current=load('parity/temp/'+run+'/'+name+'/pixels');
  const varied=new Set([repeat,control].flatMap(m=>m.tracks.find(t=>t.name===name).changes.map(x=>x.id)));
  assert.equal(earlier.length,current.length);
  for(const [i,r] of current.entries()){
    const a=earlier[i];
    assert.equal(a.id,r.id);assert.equal(a.now,r.now);
    if(isDisposal(name,r.id.slice(5))){
      totals(effect,r);
      const read=p=>PNG.sync.read(fs.readFileSync(join(root,'parity/temp',p,r.id+'.png')));
      const left=read(name+'/reference'),right=read(run+'/'+name);
      assert.equal(difference(left,right).changed,r.changed);
      for(let j=0;j<left.data.length;j+=4){
        let d=0;
        for(let k=j;k<j+4;k++)d=Math.max(d,Math.abs(left.data[k]-right.data[k]));
        if(d)histogram[d]--;
      }
      continue;
    }
    totals(all,r);
    totals(varied.has(r.id)?variable:stable,r);
    const info=output(r,name);
    rows.push(info);
    if(a.changed && !r.changed)gains.push(info);
    if(!a.changed && r.changed)losses.push(info);
    if(r.changed>a.changed || r.absoluteError>a.absoluteError)regressions.push({
      ...info,prior:a.changed,priorError:a.absoluteError,variable:varied.has(r.id),
    });
  }
}
for(const [key,value] of Object.entries(all))assert.equal(scope.required[key],value,key);
for(const [key,value] of Object.entries(effect))assert.equal(scope.accepted[key],value,key);
assert.equal(Object.values(histogram).reduce((v,q)=>v+q,0),all.changed);
assert.ok(Object.values(histogram).every(x=>x>=0));
assert.equal(scope.required.exact-old.required.exact,gains.length-losses.length);
assert.equal(all.frames,2279);assert.equal(effect.frames,75);
const regressionCounts={
 pixelIncreases:regressions.filter(t=>t.changed>t.prior).length,
 errorIncreases:regressions.filter(t=>t.absoluteError>t.priorError).length,
};
const result={
  run,prior:previous,raw,scope:scope.status,required:all,priorRequired:old.required,accepted:effect,
  metric:'Maximum absolute per-channel delta at each unequal pixel. Required frames include those with variation across the three Chrome captures. They remain compared to the first capture.',
  stable,variable,histogram,gains,losses,regressionCounts,regressions,
  mostPixels:rows.sort((a,b)=>b.changed-a.changed).slice(0,15),
  mostError:rows.sort((a,b)=>b.absoluteError-a.absoluteError).slice(0,15),
};
fs.writeFileSync(join(root,path+'-accuracy.json'),JSON.stringify(result,null,2)+'\n',{flag:'wx'});
console.log({all,stable,variable,one:histogram[1],gains:gains.length,losses:losses.length,regressionCounts});

