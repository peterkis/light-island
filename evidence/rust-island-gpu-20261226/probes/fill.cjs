// Measure isolated translated, rounded cards on a flat opaque surface.
const {chromium}=require('@playwright/test'),{PNG}=require('playwright-core/lib/utilsBundle');
const fs=require('node:fs'),path=require('path');
const id=process.argv[2], width=2048,height=1536;
if(!/^[a-z0-9-]+$/.test(id))throw Error('Use a new sample ID');
const base=path.resolve(__dirname,'../temp/bands',id);
if(fs.existsSync(base))throw Error('Keep prior measurements');
const modes=['base','content','layer','paper','mask','group','sublayer','forced','pixel'];
const colors=['rgb(28 28 30)','rgb(255 255 255 / .14)','#0a84ff'];
const results={modes,colors,width,height,tests:[]};
(async()=>{
 fs.mkdirSync(base,{recursive:true});
 const browser=await chromium.launch({headless:true,channel:'chrome'});
 try {
  const page=await browser.newPage({offline:true,omitBackground:true,deviceScaleFactor:1,viewport:{width,height}});
  results.version=browser.version();
  await page.setContent('<style>html,body{margin:0;overflow:hidden;background:#000}div{position:absolute;width:72px;height:28px}span{display:block;width:100%;height:28px;border-radius:14px}</style>');
  for(let mode of modes){
   const grid=await page.evaluate(({mode,colors})=>{
     document.body.replaceChildren();
     const out=[];
     for(let i=0;i<colors.length*256;i++){
       const x=i%24*84+5,y=Math.floor(i/24)*46+5,t=(i%256)/256,k=Math.floor(i/256);
       const p=document.createElement('div');
       const opacity=1-t/8;
       p.style.cssText='top:'+y+'px;left:'+x+'px;transform:translateY('+t+'px);opacity:'+opacity;
       if(mode==='will')p.style.willChange='transform,opacity';
       if(mode==='hidden')p.style.overflow='hidden';
       if(mode==='plain')p.style.opacity='1';
       const b=document.createElement('span');b.style.background=colors[k];
       p.appendChild(b);b.style.textAlign='center';b.style.lineHeight='28px';
       if(mode!=='base')b.textContent='test';
       if(mode==='layer'||mode==='forced')p.style.transform='translate3d(0,'+t+'px,0)';
       if(mode==='forced')p.style.willChange='transform,opacity';
       if(['paper','mask','group','sublayer','pixel'].includes(mode)){
         const root=document.createElement('main');root.style.cssText='position:absolute;left:'+x+'px;top:'+y+'px;width:74px;height:34px;';
         p.style.left='0px';p.style.top='0px';
         if(mode==='paper'||mode==='mask')root.style.maskImage='linear-gradient(to top,transparent -12%,#000 0%)';
         if(mode==='paper'||mode==='sublayer')root.style.overflow='auto';
         if(mode==='group'||mode==='mask')root.style.opacity='.999';
         if(mode==='pixel')root.style.filter='blur(0px)';
         root.appendChild(p);document.body.appendChild(root);
       }else document.body.appendChild(p);out.push({x,y,t,k,opacity:mode==='plain'?1:opacity});
     }
     return out;
   },{mode,colors});
   const b=await page.screenshot({omitBackground:true});
   fs.writeFileSync(path.join(base,mode+'.png'),b,{flag:'wx'});
   const image=PNG.sync.read(b);
   for(let {x,y,t,k,opacity} of grid) {
     const sample=(offset)=>[...image.data.subarray(((y+offset)*width+x+34)*4,((y+offset)*width+x+34)*4+3)];
     results.tests.push({mode,t,k,opacity,top:sample(0),body:sample(2),bottom:sample(28)});
   }
  }
 }finally{await browser.close()}
 fs.writeFileSync(path.join(base,'measured.json'),JSON.stringify(results),{flag:'wx'});
 for(let mode of modes)console.log(mode,results.tests.filter(v=>v.mode===mode&&v.k===0&&(v.t*16)%1===0).map(v=>v.top[0]+'/'+v.bottom[0]).join(','));
})().catch(e=>{console.error(e);process.exitCode=1})
