const fs=require('node:fs'),assert=require('node:assert/strict'),path=require('node:path');
const phases=['init','shell','content','otherScene','signals','prepRegion','draw','upload','commitRegion','shadow','shadowUpload','otherWindows','diagnostics'];
const dist=r=>{let a=[...r].sort((x,y)=>x-y),n=a.length;
 assert.ok(n&&a.every(Number.isFinite));let m=x=>+x.toFixed(3);
 return {n,avg:m(a.reduce((a,b)=>a+b,0)/n),p50:m(a[Math.ceil(n*.5)-1]),p95:m(a[Math.ceil(n*.95)-1]),max:m(a[n-1])}};
for(const tag of process.argv.slice(2)){
 const dir=path.join(__dirname,'../performance',tag);
 const read=f=>JSON.parse(fs.readFileSync(path.join(dir,f+'.json')));
 const timing=read('ns'),run=read('results');
 assert.equal(run.status,'PASS');assert.deepEqual(run.remaining,[[],[]]);assert.equal(run.exit,0);
 assert.ok(timing.length>200);
 const exp=run.renderer==='gpu'?1:0;
 const records={};let pos=0,wasExpanded=false;
 for(const [i,s] of timing.entries()){
   if(s[16]>30000||!s[16])continue;
   assert.equal(s.length,43);assert.equal(s[18],exp);
   let interval=i?(s[0]-timing[i-1][0])/1e3:null;
   const costs=s.slice(1,14).map(n=>n/1e6),total=costs.reduce((a,b)=>a+b);
   if(s[14] && !wasExpanded)pos=s[0];wasExpanded=s[14];
   const dt=(s[0]-pos)/1e3;
   const item={sub:s.slice(19,31).map(v=>v/1e6),counts:s.slice(31,43),dt,interval,start:s[0]/1000,expanded:s[14],width:s[15]/10,elapsed:total,costs};
   const key=s[14]?'open':'close';
   for(let k of [key,'active',...(s[14]&&dt>=100?[dt<420?'opening':'openHold']:[])]) (records[k]??=[]).push(item);
 }
 const result={executable:run.sha256,renderer:run.renderer};
 for(const [k,list] of Object.entries(records)){
  const aggregate=name=>dist(list.map(v=>v[name]));
  const per=Object.fromEntries(phases.map((name,j)=>[name,dist(list.map(v=>v.costs[j]))]));
  const cadence=dist(list.map(x=>x.interval).filter(v=>v>0&&v<100));
  const total=aggregate('elapsed');
  result[k]={cadence,total,per,overBudget:list.filter(x=>x.elapsed>1000/60).length};
  const show=d=>[d.avg,d.p50,d.p95,d.max].join('/');
  console.log(tag,k,list.length,'work avg/p50/p95/max',show(total),'loop',show(cadence),'over budget',result[k].overBudget);
  const subNames=['format','layout','scratch','drawText','copy','measure','raster','smooth','clip','icon','text'];
  const stats=Object.fromEntries(subNames.map((name,j)=>[name,dist(list.map(x=>x.sub[j]))]));
  const occurrences=Object.fromEntries(subNames.map((name,j)=>[name,list.reduce((s,r)=>s+r.counts[j],0)]));
  result[k].costs=stats; result[k].calls=occurrences;
  console.log('mean / p95',Object.entries(stats).map(([a,u])=>a+'='+u.avg+'/'+u.p95).join(' '),'content='+per.content.avg+'/'+per.content.p95);
 }
 fs.writeFileSync(path.join(dir,'segments.json'),JSON.stringify(result,null,2)+'\n',{flag:'wx'});
}
