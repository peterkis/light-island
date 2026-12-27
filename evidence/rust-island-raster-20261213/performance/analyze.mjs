// Recompute every summary from owned process snapshots and HRGN changes.
// Run from the project root with an output directory created by the benchmark.
import {readFileSync,writeFileSync} from 'node:fs';
import {createHash} from 'node:crypto';
import assert from 'node:assert/strict';
import {resolve,join} from 'node:path';
import {fileURLToPath} from 'node:url';

const [input,...extra]=process.argv.slice(2);
assert.ok(input && !extra.length, 'Expected <benchmark run directory>');
const root=resolve(input);
const raw=readFileSync(join(root,'results.json'));
const data=JSON.parse(raw);
const sha=bytes=>createHash('sha256').update(bytes).digest('hex');
assert.equal(data.status,'PASS');
assert.equal(data.smoke,false,'Smoke runs are not benchmarks');
assert.deepEqual(data.trialOrder,['original','rust','rust','original','original','rust','rust','original']);
assert.equal(data.trials.length,8);
assert.equal(data.logicalCPUs>0,true);
assert.deepEqual(data.remainingApps,[]);
assert.deepEqual(data.remainingListeners,[]);
assert.equal(data.sourceSHA256,sha(readFileSync(data.source)));
assert.equal(data.probeSHA256,sha(readFileSync('scripts/compare-island-performance.py')));
assert.equal(data.qaSHA256,sha(readFileSync('scripts/qa-native-rust.py')));
const phases=['idle','openClose','countdown'];
const directions=['open','close'];
const median=values=>{
 const sorted=[...values].sort((a,b)=>a-b);
 const half=Math.floor(values.length/2);
 assert.ok(values.length);
 return values.length%2?sorted[half]:(sorted[half-1]+sorted[half])/2;
};
const rounded=n=>+n.toFixed(5);
const avg=v=>v.reduce((s,a)=>a+s,0)/v.length;
const stats=v=>{
 assert.ok(v.length>0&&v.every(Number.isFinite));
 const sorted=[...v].sort((a,b)=>a-b);
 return {n:v.length,median:rounded(median(v)),avg:rounded(avg(v)),min:rounded(sorted[0]),
         max:rounded(sorted.at(-1)),p95:rounded(sorted[Math.ceil(v.length*.95)-1])};
};
function calcPhase(t,name) {
 const p=t.phases[name],rows=p.samples;
 assert.ok(rows.length>=20);
 const secs=(rows.at(-1).ms-rows[0].ms)/1000;
 assert.ok(Math.abs(secs-p.seconds)<.001);
 assert.ok(Math.abs(secs-(name==='openClose'?8.1:6))<.5);
 const all=new Set(rows.flatMap(r=>Object.keys(r.processes)));
 const details=Array.from(all,k=>rows.map(r=>r.processes[k]).filter(Boolean));
 const maxProcs=Math.max(...rows.map(r=>Object.keys(r.processes).length));
 assert.equal(maxProcs,p.maxProcesses);
 assert.equal(p.churn,rows.some(r=>Object.keys(r.processes).length!==all.size));
 for(const r of rows){
  const ps=Object.values(r.processes);
  assert.ok(ps.some(x=>x.pid===t.pid&&x.created===t.created&&x.name==='samewave-island.exe'));
  for(const q of ps) {
   assert.ok(q.private>0&&q.ws>0&&q.cpu>=0);
   if(q.pid!==t.pid) {
    assert.equal(q.name.toLowerCase(),'msedgewebview2.exe');
    assert.ok(ps.some(a=>a.pid===q.ppid));
   }
  }
 }
 if(t.client==='rust')assert.equal(maxProcs,1);
 else assert.ok(maxProcs>1);
 const totals={};
 const decisions={tree:()=>true,host:q=>q.pid===t.pid,webview:q=>q.pid!==t.pid};
 for(const [group,match]of Object.entries(decisions)){
  const cpu=details.filter(q=>match(q[0])).reduce((s,q)=>s+q.at(-1).cpu-q[0].cpu,0);
  const values=field=>rows.map(row=>Object.values(row.processes).filter(match).reduce((a,q)=>a+q[field],0)/1048576);
  const privateMiB=values('private'),workingSetMiB=values('ws');
  const metric=p.metrics[group];
  assert.ok(Math.abs(cpu-metric.cpuSeconds)<.0001);
  assert.ok(Math.abs(avg(privateMiB)-metric.privateMiB.mean)<.001);
  assert.ok(Math.abs(avg(workingSetMiB)-metric.workingSetMiB.mean)<.001);
  totals[group]={cpuMsPerSecond:rounded(cpu*1000/secs),cpuMachinePct:rounded(cpu*100/secs/data.logicalCPUs),
    privateMiB:rounded(avg(privateMiB)),workingSetMiB:rounded(avg(workingSetMiB)),peakPrivateMiB:rounded(Math.max(...privateMiB))};
 }
 return {maxProcs,churn:p.churn,seconds:secs,samples:rows.length,...totals};
}
function calcDirection(t,dir){
 const rows=t.traces.filter(r=>r.direction===dir);
 assert.equal(rows.length,3);
 for(const r of rows){
  const stamps=r.changes.filter(r=>r[0]<=500).map(r=>r[0]);
  assert.deepEqual(r.intervalMs,stamps.slice(1).map((n,i)=>+(n-stamps[i]).toFixed(3)));
  assert.equal(r.firstChangedMs,r.changes[0][0]);
  assert.equal(r.first500msCount,stamps.length);
  assert.ok(stamps.length>=3 && r.polls>50);
 }
 return {latencyMs:rows.map(x=>x.firstChangedMs),httpMs:rows.map(x=>x.responseMs),
    lastChangeMs:rows.map(x=>x.lastChangedMs),first500msCount:rows.map(x=>x.first500msCount),
    intervalMs:rows.flatMap(x=>x.intervalMs),pollMedianMs:rows.map(x=>x.pollMs.median),
    polls:rows.reduce((s,x)=>s+x.polls,0),misses:rows.reduce((s,x)=>s+x.misses,0)};
}
const trials=data.trials.map((t,i)=>{
 assert.equal(t.status,'PASS');assert.equal(t.cleanupPassed,true);assert.equal(t.exitCode,0);
 assert.equal(t.motion.mode,'full');assert.equal(t.motion.surface,'idle');assert.equal(t.motion.online,'online');
 assert.equal(data.trialOrder[i],t.client); assert.equal(t.commands.length,6);
 assert.deepEqual(t.commands.map(t=>t.expand),[true,false,true,false,true,false]);
 assert.equal(t.sha256,sha(readFileSync(t.exe)));
 assert.deepEqual(t.canvas,data.trials[0].canvas);assert.equal(t.dpi,data.trials[0].dpi);
 return {index:i+1,client:t.client,pid:t.pid,firstRegionMs:t.firstRegionMs,sha256:t.sha256,
     profileDirsAfterExit:t.profileDirsAfterExit,
     phases:Object.fromEntries(phases.map(k=>[k,calcPhase(t,k)])),
     trace:Object.fromEntries(directions.map(k=>[k,calcDirection(t,k)]))};
});
function cohort(client){
 const source=trials.filter(t=>t.client===client);
 assert.equal(new Set(source.map(t=>t.sha256)).size,1);
 const phasesByName={};
 for(const k of phases){
  const cases=source.map(t=>t.phases[k]);
  const metrics={};
  for(const role of ['tree','host','webview']){
   metrics[role]=Object.fromEntries(Object.keys(cases[0][role]).map(key=>[key,stats(cases.map(c=>c[role][key]))]));
  }
  phasesByName[k]={...metrics,processes:stats(cases.map(c=>c.maxProcs)),churn:cases.filter(c=>c.churn).length};
 }
 const trace={};
 for(const d of directions){
  const sets=source.map(t=>t.trace[d]);
  trace[d]=Object.fromEntries(Object.keys(sets[0]).map(key=>[
   key,Array.isArray(sets[0][key])?stats(sets.flatMap(g=>g[key])):sets.reduce((s,c)=>s+c[key],0)]));
 }
 return {sha256:source[0].sha256,firstRegionMs:stats(source.map(t=>t.firstRegionMs)),
    phases:phasesByName,trace,profileDirsAfterExit:source.reduce((s,t)=>s+t.profileDirsAfterExit,0)};
}
const original=cohort('original'),rust=cohort('rust');
const summary={status:'MEASURED',sourceHash:sha(raw),probeSHA256:data.probeSHA256,
 windows:data.windows,physicalCPUs:data.physicalCPUs,logicalCPUs:data.logicalCPUs,display:data.display,
 webViewRuntime:data.trials[0].webViewRuntime,dpi:data.trials[0].dpi,canvas:data.trials[0].canvas,started:data.started,ended:data.ended,
 metrics:'Median across four independent launches per executable. Phase memory uses the time-window sample mean in each trial. Trace medians pool 12 cycles per direction, with intervals only between changes in the first 500 ms.',
 original,rust,trials};
writeFileSync(join(root,'summary.json'),JSON.stringify(summary,null,2)+'\n',{flag:'wx'});
const template=readFileSync(new URL('./dashboard.html',import.meta.url),'utf8');
writeFileSync(join(root,'comparison.html'),template.replace('/*MEASURED*/null',()=>JSON.stringify(summary).replaceAll('<','\\u003c')),{flag:'wx'});
for(const t of [original,rust]){
 console.log(t.sha256.slice(0,12),t.firstRegionMs);
 for(const k of phases)console.log(k,'memory CPU% CPU-ms/sec',t.phases[k].tree.privateMiB.median,
   t.phases[k].tree.cpuMachinePct.median,t.phases[k].tree.cpuMsPerSecond.median,'churn',t.phases[k].churn);
 for(const d of directions)console.log(d,'first, intervals, misses',t.trace[d].latencyMs.median,
   t.trace[d].intervalMs.median,t.trace[d].intervalMs.p95,t.trace[d].misses);
}

