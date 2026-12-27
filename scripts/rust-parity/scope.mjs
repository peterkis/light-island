import assert from 'node:assert/strict';
import {createHash} from 'node:crypto';
import {readFileSync,writeFileSync} from 'node:fs';
import {join} from 'node:path';

// Only the disposal effect was waived. The original comparison and all
// geometry / motion checks still cover every frame, including this step.
export const isDisposal = (name,label) =>
  (name==='lab' || name==='reduced') && label==='burn';

function aggregate(steps) {
  const counts={};
  for(const key of ['frames','exact','visible','changed','alpha','rgb','absoluteError']) {
    counts[key]=steps.reduce((n,s)=>n+s[key],0);
  }
  counts.maxDelta=Math.max(0,...steps.map(s=>s.maxDelta));
  return counts;
}

export function splitScope({tracks,summary}) {
  const required=[],accepted=[],exceptions=[];
  const byTrack=tracks.map(track=>{
    const {name,steps}=track;
    const included=steps.filter(s=>!isDisposal(name,s.label));
    const waived=steps.filter(s=>isDisposal(name,s.label));
    for(const s of waived) exceptions.push({name,step:s.label,frames:s.frames,last:s.last});
    required.push(...included);
    accepted.push(...waived);
    return {name,required:aggregate(included),accepted:aggregate(waived)};
  });
  // Fail closed if a capture has unclassified rows or a duplicated step.
  const all=aggregate([...required,...accepted]);
  for(const [key,value] of Object.entries(all)) assert.equal(value,summary[key],key);
  const pixels=aggregate(required);
  const {sizeMismatches,motionMismatches}=summary;
  const pass=pixels.frames>0 && !pixels.changed && !sizeMismatches && !Object.keys(motionMismatches).length;
  return {status:pass?'PASS':'RED',required:pixels,accepted:aggregate(accepted),exceptions,
    geometry:{frames:summary.frames,sizeMismatches,motionMismatches},tracks:byTrack};
}

export function reportScope(path,run) {
  assert.match(run,/^run-[\dTZ-]+$/);
  const raw=readFileSync(join(path,run+'.json'));
  const comparison=JSON.parse(raw);
  assert.equal(comparison.run,run);
  const scope=splitScope(comparison);
  const result={run,comparisonSha256:createHash('sha256').update(raw).digest('hex'),
    rawStatus:comparison.status,raw:comparison.summary,...scope};
  const file=join(path,run+'-scope.json');
  writeFileSync(file,JSON.stringify(result,null,2)+'\n',{flag:'wx'});
  console.log(scope.status,file,scope.required,scope.exceptions);
  if(scope.status==='RED') process.exitCode=1;
}
