const fs=require('fs'),crypto=require("crypto"),path=require('path'),{chromium}=require('@playwright/test'),{PNG}=require('playwright-core/lib/utilsBundle');
const dir=process.argv[2];
if(!dir||fs.existsSync(dir))throw Error('Expected a new output directory');

(async()=>{
 fs.mkdirSync(dir,{recursive:true});
 const b=await chromium.launch({channel:'chrome',headless:true});
 try{
   const page=await b.newPage({viewport:{width:768,height:710},deviceScaleFactor:1,offline:true});
   const dev=await page.context().newCDPSession(page);
   const array=[];
   await page.setContent('<style>body{margin:0;background:#000}main{margin:auto;overflow:hidden;width:400px}div{position:relative;width:400px;transform-origin:50% 0;}i{position:absolute;display:block;left:20px;right:20px;background:white;}</style><main><div></div></main>');
   const updates=async(test)=>await page.evaluate(({h,clip,period,sigma,dx=0,dy=0,scale=1,extra})=>{
     const main=document.querySelector('main'),el=main.firstChild; main.style.height=clip+'px';el.style.height=h+'px';
     el.style.filter='blur('+sigma+'px)';el.style.transform='translate('+dx+'px,'+dy+'px) scale('+scale+')';el.style.willChange=extra?'filter,transform':'';
     let bars=[];for(let y=16;y+17<h;y+=period){bars.push('<i style="top:'+y+'px;height:3px"></i>')}
     el.innerHTML=bars.join('');
     document.body.getBoundingClientRect();
   },test);
   for(const sigma of [4.1692,5.1896,7.068,9.2721]){
    for(const extra of [true,false]) {
     let poses=extra?[[268,247],[268,237],[268,259],[268,241],[580,517],[580,565]]:[];
     for(let h of (extra?[210,235,247,250,251,252,253,254,255,256,257,258,259,260,261,262,263,264,265,266,267,268,269,270,271,272,273,284,292,316,330,460,499,512,520,580]:[256,260,268]))poses.push([h,h]);
     for(let [h,clip]of poses){
      let test={h,clip,sigma,period:23,extra};
      await updates(test);
      const bytes=Buffer.from((await dev.send('Page.captureScreenshot',{format:'png',optimizeForSpeed:true})).data,'base64');
      const png=PNG.sync.read(bytes);
      const values=Array.from({length:clip},(_,y)=>png.data[4*(384+y*768)]);
      array.push({...test,values,sha:crypto.createHash('sha256').update(bytes).digest('hex')});
     }
     console.log(sigma,extra,array.length);fs.writeFileSync(dir+'/cases.json',JSON.stringify({version:b.version(),array}))
    }
   }
 }finally{await b.close()}
})().catch(e=>{console.error(e);process.exitCode=1})
