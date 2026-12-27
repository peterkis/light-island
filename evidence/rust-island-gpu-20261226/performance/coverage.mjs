// Independent check of cadence and coverage. Keep insufficient attempts on disk.
import {readFileSync,writeFileSync} from 'node:fs';
import {resolve,join} from 'node:path';
import {createHash} from 'node:crypto';
import assert from 'node:assert/strict';
const root=resolve(process.argv[2]);
const raw=readFileSync(join(root,'results.json'));
const run=JSON.parse(raw);
const selection=JSON.parse(readFileSync(join(root,'selection.json')));
const dataSha256=createHash('sha256').update(raw).digest('hex');
assert.equal(selection.status,'PASS');
assert.equal(dataSha256,selection.dataSha256);
assert.equal(run.trials.length,18);
assert.equal(run.status,'PASS');
const records=[],issues=[];
const round=n=>+n.toFixed(3);
const range=a=>[Math.min(...a),Math.max(...a)];
const counters={presented:0,body:0,filters:0};
for(const t of run.trials){
  assert.equal(t.gpuCounters,true);
  if(t.client==='gpu'){
    counters.presented+=t.presented;
    counters.body+=t.gpuiBodies;
    counters.filters+=t.filtered;
  }
  assert.deepEqual(t.flags,t.client==='original'?['--qa-cdp']:['--qa-native','--renderer='+t.client]);
  for(const phase of ['idle','openClose','countdown']){
    const p=t.phases[phase];
    const values=p.samples.map(r=>r.ms);
    const gaps=values.slice(1).map((ms,i)=>ms-values[i]);
    const target=phase==='openClose'?8.1:6;
    const seconds=(values.at(-1)-values[0])/1000;
    const row={
      launch:t.index,client:t.client,phase,targetSeconds:target,actualSeconds:round(seconds),
      startsAtMs:values[0],sampleCount:values.length,largestGapMs:round(Math.max(...gaps)),
      engines:p.gpu.samplesWithEngines,memory:p.gpu.samplesWithMemory,processes:p.maxProcesses,churn:p.churn
    };
    records.push(row);
    if(Math.abs(seconds-target)>=.5||Math.min(...gaps)<=0||values.length<20)issues.push(row);
  }
}
assert.equal(records.length,54);
const observations=run.trials.flatMap(x=>x.desktop);
assert.equal(observations.length,72);
const totals={
  status:issues.length?'RED':'PASS',dataSha256,counters,
  resourceWindows:records.length,resourceSamples:records.reduce((n,p)=>n+p.sampleCount,0),
  countRange:range(records.map(p=>p.sampleCount)),maxGapMs:Math.max(...records.map(p=>p.largestGapMs)),
  durationErrorMs:range(records.map(p=>Math.round((p.actualSeconds-p.targetSeconds)*1000))),
  dxgi:observations.length,merged:observations.reduce((n,o)=>n+o.mergedUpdates,0),
  hrgn:run.trials.reduce((n,t)=>n+t.traces.length,0),issues
};
writeFileSync(join(root,'coverage.json'),JSON.stringify({...totals,records},null,2)+'\n',{flag:'wx'});
console.log(JSON.stringify(totals));
if(issues.length)process.exitCode=1;
