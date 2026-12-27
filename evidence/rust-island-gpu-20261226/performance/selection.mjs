// Confirm the exclusion rule was applied at every preassigned position.
import assert from 'node:assert/strict';
import {createHash} from 'node:crypto';
import fs from 'node:fs';
import path from 'node:path';

const root=path.resolve(process.argv[2]);
const read=n=>JSON.parse(fs.readFileSync(path.join(root,n+'.json')));
const raw=read('results'),q=read('quiet');
const sha=f=>createHash('sha256').update(fs.readFileSync(f)).digest('hex');
assert.equal(q.driver,sha('scripts/compare-island-performance.py'));
assert.equal(q.wrapper,sha(new URL('../probes/quiet-benchmark.py',import.meta.url)));
assert.equal(raw.status,'PASS');
assert.equal(raw.smoke,false);
assert.equal(raw.trials.length,18);
assert.deepEqual(q.accepted,raw.trialOrder);
const list=[],excluded=[];
for(const [i,event] of q.attempts.entries()){
 assert.equal(event.slot,i+1);
 assert.equal(event.index,list.length+1);
 assert.equal(event.mode,raw.trialOrder[list.length]);
 assert.ok(event.ended>=event.started);
 if(event.inputChanged||event.pointerChanged) {
   assert.equal(event.decision,'excluded-input');
   assert.equal(event.original.cleanupPassed,true);
   assert.equal(event.original.exitCode,0);
   excluded.push([event.slot,event.index,event.mode,event.original.status,event.failure]);
 } else {
   assert.equal(event.decision,'accepted');
   assert.ok(!event.failure);
   const t=raw.trials[list.length];
   assert.equal(t.index,event.index);assert.equal(t.status,'PASS');
   assert.equal(t.exitCode,0);assert.equal(t.cleanupPassed,true);
   assert.deepEqual(t.cursorBefore,t.cursorAfter);
   assert.equal(t.client,event.mode);
   list.push(t.client);
 }
}
assert.deepEqual(list,raw.trialOrder);
const o=read('observer');
assert.equal(o.wrapper,sha(new URL('../probes/priority-benchmark.py',import.meta.url)));
assert.equal(o.observer,raw.observerSHA256);
for(const t of raw.trials){assert.ok(o.verified.filter(e=>e.appPid===t.pid&&e.scheduling==='ABOVE_NORMAL').length>=4)}
const summary={status:'PASS',rule:q.rule,attempts:q.attempts.length,selected:list.length,
 excluded,order:list,quietLogSha256:sha(path.join(root,'quiet.json')),dataSha256:sha(path.join(root,'results.json'))};
fs.writeFileSync(path.join(root,'selection.json'),JSON.stringify(summary,null,2)+'\n',{flag:'wx'});
console.log(JSON.stringify(summary));
