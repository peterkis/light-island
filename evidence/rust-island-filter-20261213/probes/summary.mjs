// Reconcile development probes with their frozen v25 control. All variants
// compare the renderer output after painting. No profile is fitted to frames.
import fs from 'node:fs';
import {fileURLToPath} from 'node:url';
import {join} from 'node:path';
import {createHash} from 'node:crypto';
import assert from 'node:assert/strict';

const root=fileURLToPath(new URL('../',import.meta.url));
const raw=(...p)=>fs.readFileSync(join(root,...p));
const read=(...p)=>JSON.parse(raw(...p));
const digest=(...p)=>createHash('sha256').update(raw(...p)).digest('hex');
const control='run-2026-12-13T01-15-35-589Z';
const variants=['ctrl','rawq','evenq','pair7','pair9','pair','pairq','allq'];
function compare(tr){
  const ref=read('parity','temp',control,tr,'pixels.json');
  const poses=read('parity','temp',control,tr,'geometry.json');
  const rows=v=>read('temp','measure26',v+'-'+tr,'geometry.json');
  const base=rows('ctrl');
  const mismatches=[];
  for(const sample of base){
    const expected=ref[Number(sample.id.slice(0,4))];
    assert.equal(expected.id,sample.id);
    if(expected.absoluteError!==sample.error || expected.changed!==sample.changed){
      mismatches.push({id:sample.id,prior:expected.changed,probe:sample.changed,priorError:expected.absoluteError,probeError:sample.error});
    }
  }
  // The diagnostic lab replay began in the late alert state. Record those
  // earlier differences explicitly. Reject any change in the stack control
  // or mismatch in the independently reproduced read portion.
  if(tr==='stack')assert.deepEqual(mismatches,[]);
  if(tr==='lab')assert.ok(mismatches.every(item=>item.id.endsWith('-summary')));
  const cases=variants.map(name=>{
    const data=rows(name);
    assert.deepEqual(data.map(f=>f.id),base.map(f=>f.id));
    const groups=Object.fromEntries(['wide','medium','small'].map(key=>[key,{frames:0,changed:0,error:0}]));
    for(const f of data){
      const shape=poses[Number(f.id.slice(0,4))].frame.content;
      const sigma=shape.blur*shape.scale;
      const group=groups[sigma>4?'wide':sigma>2/3?'medium':'small'];
      group.frames++;group.changed+=f.changed;group.error+=f.error;
    }
    return {name,sha256:digest('temp','measure26',name+'-'+tr,'geometry.json'),...groups};
  });
  return {tr,controlDifferences:mismatches,scope:tr==='lab'?'Partial replay starting at event 137. Only compare these versions against their own control.':'Full replay, measurements of filtered stages.',cases};
}
const stages=['stack','lab'].map(compare);
const height=['stack','lab','dock'].map(track=>{
 const get=key=>read('temp','measure26',key+'-'+track,'geometry.json');
 const old=get('cg'),now=get('ti');
 assert.deepEqual(old.map(f=>f.id),now.map(f=>f.id));
 return {track,appliedToAll:now.map((t,i)=>({id:t.id,before:old[i].changed,after:t.changed,absoluteChange:t.error-old[i].error})).filter(t=>t.before!==t.after||t.absoluteChange!==0)};
});
const shell=read('temp','edges-control.json');
const geometry=['full','rev','short','slope'].map(name=>{
 const data=read('temp','edges-gpu'+name+'.json');
 assert.equal(data.length,shell.length);
 let gained=0,lost=0,changed=0,worse=0;
 for(const [i,t] of data.entries()){
   const s=shell[i];
   assert.equal(t.id,s.id);
   assert.equal(t.track,s.track);
   gained+=Number(!t.n&&s.n!==0);lost+=Number(!s.n&&t.n!==0);
   changed+=t.n-s.n;worse+=Number(t.n>s.n);
 }
 return {name,frames:data.length,gained,lost,changed,worse};
});
const samples=read('probes','cases.json');
assert.equal(samples.array.length,180);
const coverage=read('probes','coverage.json');
assert.equal(coverage.bytes,4096);
const scopes=read('parity',control+'-scope.json');
const record={
 scope:'Controlled rendering tests only. Coverage counts for the shell refer only to alpha on non-satellite opaque-host frames. See the main comparison for every RGBA pixel.',
 control,reference:digest('parity','capture.json'),prior:scopes.required,
 stripeProbes:{chrome:samples.version,cases:samples.array.length,sha256:digest('probes','cases.json')},
 stages,height,geometry,coverage,
};
fs.writeFileSync(join(root,'probes','experiments.json'),JSON.stringify(record,null,2)+'\n',{flag:'wx'});
console.log(JSON.stringify({height,geometry}));
