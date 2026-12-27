// Independent filter experiment. Draw deterministic combs and gradients in CSS.
// Every reference below is rendered from the described anonymous patterns only.
const {chromium}=require('@playwright/test');
const {PNG}=require('playwright-core/lib/utilsBundle');
const fs=require('node:fs'),path=require('node:path'),crypto=require('node:crypto');
const tag=process.argv[2];
if(!/^[a-z][a-z0-9-]*$/.test(tag))throw Error('Output tag');
const out=path.join(__dirname,'../temp/transfer',tag);
if(fs.existsSync(out))throw Error('New output only');
const width=184,height=80,sigmas=[0,.1,.18,.227,.35,.48,.6001,.662,.669,.71,.887,1,1.1158,1.3042,1.4788,1.9871,2,2.09,2.8436,3.2112,3.87,4,4.215,5.18,6.3,8.01,9.7421,10.399,12,14.0118];
const cols=6,rows=sigmas.length/cols,side=width+48,band=height+48;
const viewport={width:cols*side,height:rows*band};
const alphas=[1,.9337,.8784,.5317,.2778];
const cases=[];
(async()=>{
 fs.mkdirSync(out,{recursive:true});
 const browser=await chromium.launch({channel:'chrome',headless:true});
 try {
  const p=await browser.newPage({viewport,offline:true,deviceScaleFactor:1});
  await p.setContent('<style>body{margin:0;overflow:hidden;background:black}canvas{position:absolute;display:block;transform-origin:50% 0}</style>');
  for(let i=0;i<sigmas.length;i++)cases.push({x:(i%cols)*side+24,y:Math.floor(i/cols)*band+24,sigma:sigmas[i]});
  const input=await p.evaluate(({cases,width,height})=>{
   let src='';
   for(const c of cases){
    const layer=document.createElement('canvas');layer.width=width;layer.height=height;
    layer.style.cssText='left:'+c.x+'px;top:'+c.y+'px;filter:blur('+c.sigma+'px);';
    const ctx=layer.getContext('2d'),img=ctx.createImageData(width,height);
    for(let y=0;y<height;y++)for(let x=0;x<width;x++){
     // R solely varies horizontally, G only vertically, B varies along both axes.
     const k=(width*y+x)*4;
     const r=x<70?(x%7<3?255:0):x<124?(x*97+37)%256:Math.min(255,(x-123)*4);
     const g=y<39?(y%3===2?239:7):(y*61+17)%256;
     const b=(x*177+y*7+x*y*37)%256;
     img.data.set([r,g,b,255],k);
    }
    ctx.putImageData(img,0,0);
    if(!src)src=layer.toDataURL().split(',')[1];
    document.body.appendChild(layer);
   }
   return src;
  },{width,height,cases});
  fs.writeFileSync(path.join(out,'pattern.png'),Buffer.from(input,'base64'),{flag:'wx'});
  const frames=[];
  for(const promoted of [false,true])for(const a of alphas){
    await p.evaluate(({a,promoted})=>new Promise(resolve=>{
       for(let e of document.querySelectorAll('canvas')){
        e.style.opacity=a;e.style.willChange=promoted?'transform,filter,opacity':'auto';
       }
       requestAnimationFrame(()=>requestAnimationFrame(()=>resolve()));
    }),{a,promoted});
    const file=(promoted?'promoted':'plain')+'-'+a+'.png';
    let png=await p.screenshot();
    const image=PNG.sync.read(png);
    if(image.width!==viewport.width||image.height!==viewport.height)throw Error('Wrong capture');
    fs.writeFileSync(path.join(out,file),png,{flag:'wx'});
    frames.push({a,promoted,file,sha256:crypto.createHash('sha256').update(png).digest('hex')});
  }
  let meta={version:browser.version(),width,height,viewport,cases,frames};
  fs.writeFileSync(path.join(out,'cases.json'),JSON.stringify(meta,null,2)+'\n',{flag:'wx'});
  console.log(meta.version,frames.length+' sets of '+sigmas.length+' independent patterns');
 }finally{await browser.close()}
})().catch(e=>{console.error(e);process.exitCode=1});
