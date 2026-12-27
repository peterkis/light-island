// Compare complete, unfiltered passes of the original transparent timeline.
// node progression.mjs <old-capture> <old-run> <new-capture> <new-run> <output>
import {readFileSync,writeFileSync} from 'node:fs';
import {join} from 'node:path';
import {createHash} from 'node:crypto';
import assert from 'node:assert/strict';
const [oldDir,oldRun,newDir,newRun,output]=process.argv.slice(2);
const load=f=>JSON.parse(readFileSync(f,'utf8'));
const sha=f=>createHash('sha256').update(readFileSync(f)).digest('hex');
const open=(dir,id)=>{
  assert.match(id,/^run-[\dTZ-]+$/);
  const manifest=join(dir,id+'.json');
  const data=load(manifest);
  assert.equal(data.run,id);
  return {data,meta:{id,exe:data.sha256,capture:sha(join(dir,'capture.json')),report:sha(manifest)},read:track=>load(join(dir,'temp',id,track,'pixels.json'))};
};
const before=open(oldDir,oldRun),after=open(newDir,newRun);
assert.equal(before.meta.capture,after.meta.capture);
assert.deepEqual(before.data.tracks.map(t=>t.name),after.data.tracks.map(t=>t.name));
function summarize(rows) {
  const sum=field=>rows.reduce((v,r)=>v+r[field],0);
  return {frames:rows.length,exact:rows.filter(r=>r.changed===0).length,
    changed:sum('changed'),visible:sum('visible'),alpha:sum('alpha'),absoluteError:sum('absoluteError')};
}
function compare(a,b) {
  assert.equal(a.length,b.length);
  const delta={before:summarize(a),after:summarize(b),newExact:[],lostExact:[],pixelIncreases:[],errorIncreases:[]};
  b.forEach((row,i)=>{
    const old=a[i];
    assert.equal(row.id,old.id);assert.equal(row.now,old.now);
    if(!row.changed && old.changed) delta.newExact.push(row.id);
    if(row.changed && !old.changed) delta.lostExact.push(row.id);
    if(row.changed>old.changed) delta.pixelIncreases.push([row.id,row.changed-old.changed]);
    if(row.absoluteError>old.absoluteError) delta.errorIncreases.push([row.id,row.absoluteError-old.absoluteError]);
  });
  return delta;
}
function verify(summary,total) {
 for(const name of Object.keys(summary))assert.equal(summary[name],total[name],name);
}
const a=[],b=[];
const tracks=after.data.tracks.map((track,i)=>{
 const name=track.name,aa=before.read(name),bb=after.read(name);
 const d=compare(aa,bb);
 verify(d.before,before.data.tracks[i]);verify(d.after,track);
 const steps=Object.keys(Object.groupBy(bb,r=>r.id.slice(5))).map(step=>{
   const inStep=r=>r.id.slice(5)===step;
   const {before,after}=compare(aa.filter(inStep),bb.filter(inStep));
   return {step,before,after};
 });
 a.push(...aa.map(f=>({...f,id:name+'/'+f.id})));b.push(...bb.map(f=>({...f,id:name+'/'+f.id})));
 return {name,...d,steps};
});
const summary=compare(a,b);
verify(summary.before,before.data.summary);verify(summary.after,after.data.summary);
writeFileSync(output,JSON.stringify({before:before.meta,after:after.meta,summary,tracks},null,2)+'\n',{flag:'wx'});
console.log(summary.before,summary.after,'gained',summary.newExact.length,'lost',summary.lostExact.length,
            'changed increases',summary.pixelIncreases.length,'absolute increases',summary.errorIncreases.length);

