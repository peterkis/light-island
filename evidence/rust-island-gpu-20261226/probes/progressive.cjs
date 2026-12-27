// Isolated path measurements. Length, start offset and position are all
// generated from geometry; no UI screenshot or captured animation is used.
const fs=require('node:fs'),path=require('node:path');
const {chromium}=require('@playwright/test');
const probes=[];
for(const size of [22,24,27.5,33]) {
  for (let n=1;n<=160;n++) {
    const len=n*0.15;
    const svg='<svg width="24" height="24" viewBox="0 0 24 24" xmlns="http://www.w3.org/2000/svg"><path d="M20 6 9 17l-5-5" fill="none" stroke="#fff" stroke-linecap="round" stroke-linejoin="round" stroke-width="2" stroke-dasharray="30" stroke-dashoffset="'+(30-len)+'"/></svg>';
    probes.push({name:'dash',length:len,stroke:2,base:24,x:(64-size)*0.5,y:(64-size)*0.5,size,svg});
  }
}
(async()=>{
 const browser=await chromium.launch({headless:true,channel:'chrome'});
 try {
  const p=await browser.newPage({offline:true});
  const result=await p.evaluate(async jobs=>{
    const c=document.createElement('canvas');c.width=64*24;c.height=64*Math.ceil(jobs.length/24);
    const ctx=c.getContext('2d');
    for(let [i,p] of jobs.entries()){
      const img=new Image();
      img.src='data:image/svg+xml;charset=utf-8,'+encodeURIComponent(p.svg);
      await img.decode();
      ctx.setTransform(p.size/24,0,0,p.size/24,64*(i%24)+p.x,64*Math.floor(i/24)+p.y);
      ctx.drawImage(img,0,0);
    }
    return c.toDataURL().split(',')[1];
  },probes);
  const base=path.resolve(__dirname,'../temp/progressive');
  fs.mkdirSync(base,{recursive:true});
  fs.writeFileSync(path.join(base,'synthetic.json'),JSON.stringify(probes.map(({svg,...rest})=>rest)),{flag:'wx'});
  fs.writeFileSync(path.join(base,'synthetic.png'),Buffer.from(result,'base64'),{flag:'wx'});
  console.log('Synthetic dash paths',browser.version(),probes.length);
 } finally {await browser.close()}
})().catch(e=>{console.error(e);process.exitCode=1})
