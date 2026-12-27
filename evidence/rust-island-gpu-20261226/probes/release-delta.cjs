// Verify new diagnostic captures against a frozen release; group by animation action.
const fs=require('node:fs'),path=require('node:path'),assert=require('node:assert/strict');
const root=path.resolve(__dirname,'..');
const tag=process.argv[2],reference=process.argv[3]||'run-2026-12-26T06-07-36-128Z';
const read=(...args)=>JSON.parse(fs.readFileSync(path.join(...args)));
const folder=path.join(root,'temp/measure',tag);
const run=read(folder,'log.json');
assert.equal(run.tag,tag);
const totals={};
const cases=[];
for(let arg of run.tracks){
 const [track]=arg.split(':');
 const baseline=read(root,'parity/temp',reference,track,'pixels.json');
 const staged=read(folder,track,'geometry.json');
 for(const r of staged){
  const [num,action]=[r.id.slice(0,4),r.id.slice(5)];
  if(action==='burn')continue;
  const p=baseline[Number(num)];
  assert.equal(p.id,r.id);
  const key=track+' '+action;
  const entry={track,id:r.id,before:p.changed,pixels:r.changed,error:r.error,alpha:r.alpha,
    delta:r.changed-p.changed,deltaError:r.error-p.absoluteError,deltaAlpha:r.alpha-p.alpha};
  cases.push(entry);
  for(const k of [key,'ALL']){
    const group=totals[k]??={n:0,before:0,count:0,e:0,da:0,delta:0,err:0,up:0,down:0,plus:0,minus:0,exact:0};
    group.n++;group.before+=p.changed;group.count+=r.changed;group.e+=r.error;
    group.da+=entry.deltaAlpha;group.delta+=entry.delta;group.err+=entry.deltaError;
    if(r.changed>p.changed)group.up++;
    if(r.changed<p.changed)group.down++;
    if(p.changed&&!r.changed)group.plus++;
    if(!p.changed&&r.changed)group.minus++;
    if(!r.changed)group.exact++;
  }
 }
}
assert.ok(cases.length>0);
const rows=Object.entries(totals).filter(([k,v])=>k==='ALL'||v.up+v.down+Math.abs(v.err)+Math.abs(v.da)).sort(([,a],[,b])=>a.delta-b.delta);
for(let [k,v] of rows)console.log(k.padEnd(24),v.exact+'/'+v.n,v.count,'Δ',v.delta,'err',v.err,'gains',v.plus,'losses',v.minus,'worse',v.up,'improved',v.down);
const stats={reference,run,totals,cases};
fs.writeFileSync(path.join(folder,'against-'+reference+'.json'),JSON.stringify(stats,null,1)+'\n',{flag:'wx'});
if(!totals.ALL.up&&!totals.ALL.down&&cases.every(x=>!x.deltaError&&!x.deltaAlpha))console.log('Per-frame error totals reproduced');
