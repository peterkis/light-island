const fs=require('node:fs');
let id=process.argv[2]||'run-2026-12-26T00-52-15-330Z';
const base=__dirname+'/../parity/', all=[],read=f=>JSON.parse(fs.readFileSync(f));
let prev=process.argv[3]||'run-2026-12-13T02-29-55-118Z';
for(let {name} of read(base+id+'.json').tracks){
let rows=read(base+'temp/'+id+'/'+name+'/pixels.json');
let past=read(base+'temp/'+prev+'/'+name+'/pixels.json');
let rendered=read(base+'temp/'+id+'/'+name+'/geometry.json');
for(let action of new Set(rows.map(r=>r.id.slice(5)))){
let group=rows.filter(r=>r.id.slice(5)===action);
let sums=key=>group.reduce((n,r)=>n+r[key],0),max=key=>Math.max(...group.map(r=>r[key]));
let changed=group.filter(r=>r.changed);
if(!changed.length || action==='burn')continue;
let prevs=changed.map(r=>past[+r.id.slice(0,4)]),oldexact=prevs.filter(r=>!r.changed).length;
let maxFrame=changed.find(r=>r.changed===max('changed'));
let stable=changed.filter(r=>{let f=rendered[+r.id.slice(0,4)].frame;return f.settled&&!f.active&&f.interactive});
let summary=[name,action,changed.length+'/'+group.length,sums('changed'),sums('absoluteError'),sums('alpha'),max('maxDelta'),maxFrame.id.slice(0,4)+'='+maxFrame.changed,group.at(-1).changed,stable.length,oldexact];all.push(summary);
}}
console.log('track step diff/all changed err alpha peak worst last settled lost');
console.log(all.sort((a,b)=>b[3]-a[3]).map(r=>r.join(' ')).join('\n'));
