// Context only. No thresholds, exclusions, or corrections to the measurements.
import fs from 'node:fs';
import path from 'node:path';
import {createHash} from 'node:crypto';
import assert from 'node:assert/strict';
const folder=path.resolve(process.argv[2]);
const sha=p=>createHash('sha256').update(fs.readFileSync(p)).digest('hex');
const load=f=>JSON.parse(fs.readFileSync(path.join(folder,f+'.json')));
const q=load('quiet'),system=load('ambient'),selection=load('selection');
assert.equal(selection.status,'PASS');
assert.equal(system.measurements,sha(path.join(folder,'results.json')));
assert.equal(system.source,sha(new URL('../probes/ambient.py',import.meta.url)));
assert.equal(system.benchmark,sha(new URL('../probes/priority-benchmark.py',import.meta.url)));
const samples=system.samples;
assert.ok(samples.length>1);
function distribution(rows){
 const n=rows.length;
 assert.ok(n>0&&rows.every(r=>r.systemPct>=0&&r.systemPct<=100&&r.availableMiB>0));
 const values=rows.map(r=>r.systemPct).sort((a,b)=>a-b);
 return {count:n,min:values[0],median:+((values[Math.floor(n/2)]+values[Math.floor((n-1)/2)])/2).toFixed(2),
 p95:values[Math.ceil(.95*n)-1],max:values.at(-1),above80:rows.filter(r=>r.systemPct>80).length,
 minAvailableMiB:Math.min(...rows.map(r=>r.availableMiB))};
}
const active=[],byTrial=[],byMode={original:[],cpu:[],gpu:[]};
for(const entry of q.attempts.filter(a=>a.decision==='accepted')){
 // Whole-second timestamps. Omit both edges solely in this ambient view
 // to avoid counting the preceding or following trial.
 const first=Date.parse(entry.started)/1000,last=Date.parse(entry.ended)/1000;
 assert.ok(last>first);
 const list=samples.filter(s=>s.epoch>=first+2 && s.epoch<last);
 byTrial.push({index:entry.index,mode:entry.mode,...distribution(list)});
 active.push(...list);byMode[entry.mode].push(...list);
}
assert.equal(byTrial.length,18);
const data={
   scope:system.scope,observations:sha(path.join(folder,'ambient.json')),
   sourceHash:system.measurements,
   total:distribution(samples),duringTrials:distribution(active),
   longestIntervalSeconds:+Math.max(...samples.slice(1).map((s,i)=>s.epoch-samples[i].epoch)).toFixed(3),
   byMode:Object.fromEntries(Object.entries(byMode).map(([k,v])=>[k,distribution(v)])),byTrial
};
console.log(data.total,data.duringTrials,data.byMode,data.longestIntervalSeconds);
fs.writeFileSync(path.join(folder,'load.json'),JSON.stringify(data,null,2)+'\n',{flag:'wx'});
