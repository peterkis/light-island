const a=require('../temp/marks/'+process.argv[2]+'.json');
const sum=(b,key)=>b.reduce((s,v)=>s+Number(v[key]),0);
function report(b){return {tests:b.length,exact:b.filter(x=>!x.n).length,n:sum(b,'n'),e:sum(b,'e'),peak:Math.max(...b.map(x=>x.peak))}}
const tally={};for(let {p}of a)tally[p]=report(a.filter(r=>r.p===p));
console.log(process.argv[2],JSON.stringify(tally));
if(process.argv[3])for(let name of new Set(a.map(v=>v.name)))console.log(name,...Object.values(report(a.filter(v=>v.name===name))))
