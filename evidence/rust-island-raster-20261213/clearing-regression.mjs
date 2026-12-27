// Reconcile all unchanged frames against the prior delivery. Check both PNG
// hashes and decoded metrics. Do not remove any rows from the strict results.
import assert from 'node:assert/strict';
import {createHash} from 'node:crypto';
import {readFileSync,writeFileSync} from 'node:fs';
import {join} from 'node:path';
import {isDisposal,splitScope} from '../../scripts/rust-parity/scope.mjs';

const [root,prior,run,out]=process.argv.slice(2);
const path=(...parts)=>join(root,...parts);
const sha=file=>createHash('sha256').update(readFileSync(file)).digest('hex');
const load=file=>JSON.parse(readFileSync(file));
const get=id=>{
  assert.match(id,/^run-[\dTZ-]+$/);
  const raw=path(id+'.json');
  const scope=load(path(id+'-scope.json'));
  const record=load(raw);
  assert.equal(sha(raw),scope.comparisonSha256);
  assert.deepEqual(scope.required,splitScope(record).required);
  return {id,record,scope};
};
const a=get(prior),b=get(run);
const capture=load(path('capture.json'));
const groups=['required','accepted'];
const counts=()=>({frames:0,identical:0});
const aggregate={required:counts(),accepted:counts()};
const tracks=[];
for(const {name,frames,timeline,reference} of capture.tracks) {
  const input=path('temp',name,'timeline.json');
  assert.equal(sha(input),timeline);
  const inputs=load(input).frames;
  const browser=load(path('temp',name,'browser.json'));
  const rows=r=>load(path('temp',r.id,name,'pixels.json'));
  const initial=rows(a),current=rows(b);
  const hashes=[[],[]],totals={required:counts(),accepted:counts()};
  const original=createHash('sha256');
  for(const list of [initial,current,browser,inputs]) assert.equal(list.length,frames);
  for(const [i,row] of current.entries()) {
    const {id,now}=row;
    assert.match(id,/^\d{4}-[a-z-]+$/);
    for(const other of [initial[i],browser[i],inputs[i]]) {
      assert.equal(other.id,id);
      assert.equal(other.now,now);
    }
    original.update(browser[i].sha256);
    const accepted=isDisposal(name,id.slice(5));
    assert.equal(accepted,inputs[i].lab==='burn');
    const key=accepted?'accepted':'required';
    const pair=[a,b].map(({id:version},n)=>{
      const hash=sha(path('temp',version,name,id+'.png'));
      hashes[n].push(hash);
      return hash;
    });
    for(const target of [aggregate[key],totals[key]]) {
      target.frames++;
      if(pair[0]===pair[1]) target.identical++;
    }
    if(!accepted) {
      assert.equal(pair[0],pair[1],name+'/'+id);
      assert.deepEqual(initial[i],row,name+'/'+id);
    }
  }
  assert.equal(original.digest('hex'),reference);
  for(const [i,v] of [a,b].entries()) {
    const expected=v.record.tracks.find(track=>track.name===name).sha256;
    assert.equal(createHash('sha256').update(hashes[i].join('')).digest('hex'),expected);
  }
  tracks.push({name,...totals});
}
for(const key of groups) assert.equal(aggregate[key].frames,b.scope[key].frames);
assert.deepEqual(a.scope.required,b.scope.required);
assert.deepEqual(b.scope.exceptions.map(e=>[e.name,e.step,e.frames]),[['lab','burn',70],['reduced','burn',5]]);
const result={status:'PASS',scope:'Rust v21 vs Rust v22, not Chrome vs Rust. Compare all outputs and ensure every change is confined to the two disposal steps.',prior,run,capture:sha(path('capture.json')),before:a.scope.comparisonSha256,after:b.scope.comparisonSha256,...aggregate,tracks};
writeFileSync(out,JSON.stringify(result,null,2)+'\n',{flag:'wx'});
console.log('Verified',aggregate);
