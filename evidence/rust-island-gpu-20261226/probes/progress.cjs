const fs=require('node:fs'),path=require('node:path');
let [candidate,previous='run-2026-12-26T00-52-15-330Z']=process.argv.slice(2);
const src=__dirname+'/../parity/temp/',folder=tag=>tag.startsWith('run-')?src+tag+'/':__dirname+'/../temp/measure/'+tag+'/';
const read=p=>JSON.parse(fs.readFileSync(p));
const get=(tag,name)=>read(folder(tag)+name+(tag.startsWith('run-')?'/pixels.json':'/geometry.json'));
let diff=[],steps=[],sum=(rows,fn)=>rows.reduce((a,b)=>a+fn(b),0),worst=[];
for (let name of 'timer reverse activity lab swipe dock stack reduced'.split(' ')) {
  if(!fs.existsSync(folder(candidate)+name))continue;
  let rows=get(candidate,name),baseline=get(previous,name),byId=new Map(baseline.map(f=>[f.id,f]));
  for(let row of rows){
   let step=row.id.slice(5);
   if(step==='burn')continue;
   let old=byId.get(row.id);if(!old)continue;
   let err=row.absoluteError??row.error;
   let r={name,step,id:name+'/'+row.id,n:row.changed,e:err,d:row.changed-old.changed,de:err-(old.absoluteError??old.error),alpha:row.alpha-old.alpha,gain:old.changed>0&&row.changed===0,loss:!old.changed&&row.changed>0};
   diff.push(r);
  }
}
const values=group=>[group.length,group.filter(r=>!r.n).length,group.filter(r=>r.gain).length,group.filter(r=>r.loss).length,...['n','e','d','de','alpha'].map(k=>sum(group,r=>r[k])),group.filter(r=>r.d>0).length,group.filter(r=>r.de>0).length];
let byStep={};
for(let r of diff)(byStep[r.name+'/'+r.step]??=[]).push(r);
console.log('name frames exact gain loss changed err delta errDelta alphaDelta worseN worseErr');
for (let [name,group] of Object.entries(byStep)) if(group.some(r=>r.d||r.de||r.alpha))console.log(name,...values(group));
console.log('sum',...values(diff));
worst=diff.filter(r=>r.loss||r.de>0||r.d>0).sort((a,b)=>b.loss-a.loss||b.de-a.de);
console.log('regressions',worst.slice(0,10).map(r=>r.id+':'+r.d+','+r.de).join(' '));
if(process.env.SAVE)fs.writeFileSync(__dirname+'/../'+candidate+'-progress.json',JSON.stringify({candidate,previous,total:values(diff),byStep:Object.fromEntries(Object.entries(byStep).map(([k,v])=>[k,values(v)])),worst},null,2)+'\n',{flag:'wx'});
