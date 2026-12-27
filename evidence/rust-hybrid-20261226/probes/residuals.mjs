import assert from 'node:assert/strict';
import {readFileSync,writeFileSync} from 'node:fs';
import {createHash} from 'node:crypto';
import {createRequire} from 'node:module';
import {fileURLToPath} from 'node:url';
import {join} from 'node:path';
import {isDisposal} from '../../../scripts/rust-parity/scope.mjs';

const {PNG}=createRequire(import.meta.url)('playwright-core/lib/utilsBundle');
const base=fileURLToPath(new URL('../original/',import.meta.url));
const data=f=>JSON.parse(readFileSync(join(base,f+'.json'),'utf8'));
const sum=a=>a.reduce((x,y)=>x+y,0);
const reports=data('scope-final');
const output={sha256:reports.executable,unit:'Maximum channel difference at a changed pixel of the full unpremultiplied RGBA canvas. Only burn in lab/reduced is separate.',modes:{}};
for (const [name,record] of Object.entries(reports.comparisons)){
  const run=record.run;
  const current=data(run);
  const motion=data(run+'-motion'),proof=data(run+'-histogram');
  assert.equal(proof.rendererSHA256,reports.executable);
  assert.equal(proof.comparisonSHA256,createHash('sha256').update(readFileSync(join(base,run+'.json'))).digest('hex'));
  assert.equal(proof.summary.frames,2354);
  assert.equal(motion.frames,2354);
  assert.equal(motion.fields.length,16);
  const bins=Array.from({length:256},(_,k)=>proof.summary.histogram[k]||0);
  const byField={};
  for(const track of motion.tracks){
    for(const m of track.mismatches){
      for(const key of Object.keys(m.diff))byField[key]=(byField[key]||0)+1;
    }
  }
  let waived=0,excluded=0,settled=0,settledExact=0;
  const tracks=[];
  for(const t of current.tracks){
    const rows=data(join('temp',run,t.name,'pixels'));
    const geo=data(join('temp',run,t.name,'geometry'));
    assert.equal(geo.length,rows.length);
    const required=[];
    for(const [i,row] of rows.entries()){
      const {id}=row;
      assert.equal(geo[i].id,id);
      if(!isDisposal(t.name,id.slice(5))){
        required.push(row);
        const f=geo[i].frame;
        if(f.settled&&f.interactive&&!f.active){
          settled++;
          if(!row.changed)settledExact++;
        }
        continue;
      }
      waived++;
      const load=path=>PNG.sync.read(readFileSync(path)).data;
      const a=load(join(base,'temp',t.name,'reference',id+'.png'));
      const b=load(join(base,'temp',run,t.name,id+'.png'));
      assert.equal(a.length,b.length);
      let changes=0;
      for(let n=0;n<a.length;n+=4){
        const d=Math.max(Math.abs(a[n]-b[n]),Math.abs(a[n+1]-b[n+1]),Math.abs(a[n+2]-b[n+2]),Math.abs(a[n+3]-b[n+3]));
        if(d){bins[d]--;changes++;}
      }
      assert.equal(changes,row.changed);
      excluded+=changes;
    }
    tracks.push({track:t.name,required:required.length,exact:required.filter(r=>!r.changed).length,
                 changed:sum(required.map(r=>r.changed)),visible:sum(required.map(r=>r.visible)),
                 peak:Math.max(...required.map(r=>r.maxDelta))});
  }
  assert.equal(waived,75);
  assert.equal(excluded,record.accepted.changed);
  assert.ok(bins.every(n=>n>=0));
  assert.equal(sum(bins),record.required.changed);
  const result={settled,settledExact,anyOf16FieldsDifferent:motion.mismatched,byField,
                oneLevel:bins[1],greaterThan8:sum(bins.slice(9)),greaterThan32:sum(bins.slice(33)),
                greaterThan128:sum(bins.slice(129)),max:record.required.maxDelta};
  output.modes[name]={...result,tracks,bins};
  console.log(name,result);
}
writeFileSync(join(base,'residuals.json'),JSON.stringify(output,null,2)+'\n',{flag:'wx'});
