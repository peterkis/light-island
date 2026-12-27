// Generate all 32,895 valid nontransparent (premultiplied channel, alpha)
// combinations independent of UI assets or animation data.
const {chromium}=require('@playwright/test'),{PNG}=require('playwright-core/lib/utilsBundle');
const fs=require('fs');
(async()=>{
 const browser=await chromium.launch({channel:'chrome',headless:true});
 try {
  const page=await browser.newPage({offline:true,viewport:{width:256,height:256},deviceScaleFactor:1});
  const client=await page.context().newCDPSession(page);
  await client.send('Emulation.setDefaultBackgroundColorOverride',{color:{r:0,g:0,b:0,a:0}});
  await page.setContent('<style>body{margin:0}canvas{display:block}</style><canvas width="256" height="256"></canvas>');
  await page.evaluate(async()=>{
    const ctx=document.querySelector('canvas').getContext('2d');
    const img=ctx.createImageData(256,256);
    for(let a=1;a<=255;a++)for(let x=0;x<=a;x++){
       const c=Math.round(x*255/a);
       img.data.set([c,c,c,a],(256*a+x)*4);
    }
    ctx.putImageData(img,0,0);
    await new Promise(r=>requestAnimationFrame(()=>requestAnimationFrame(()=>r())));
  });
  const {data}=await client.send('Page.captureScreenshot',{format:'png',optimizeForSpeed:true});
  const p=PNG.sync.read(Buffer.from(data,'base64'));
  const f=Math.fround,k=f(1/255),a8=n=>f(n*k);
  const opt={
     unpremul:(x,a)=>f(f(a8(x)*f(1/a8(a)))*255),
     direct:(x,a)=>f(f(a8(x)/a8(a))*255),
     integer:(x,a)=>f(f(x/a)*255),
     norm:(x,a)=>f(f(x*f(1/a))*255),
     factor:(x,a)=>f(x*f(255/a)),
  };
  let tally=Object.fromEntries(Object.keys(opt).map(k=>[k,0]));
  let count=0,alphaError=0,reconstructed=0,halfUp=0,even=0,even32=0,bad=[],half=0;
  const round=z=>z-Math.floor(z)===.5?(Math.floor(z)+Math.floor(z)%2):Math.round(z);
  for(let a=1;a<=255;a++)for(let x=0;x<=a;x++){
     const i=(256*a+x)*4,r=p.data[i],z=255*x/a;
     for(let [key,fn] of Object.entries(opt))if(round(fn(x,a))!==r)tally[key]++; count++;if(p.data[i+3]!==a)alphaError++;
     if(Math.round(r*a/255)!==x)reconstructed++;
     if(r!==Math.round(z))halfUp++;
     if(z%1===.5)half++;
     if(r!==round(z)){even++;if(bad.length<10)bad.push({a,x,z,r})}
     if(r!==round(Math.fround(z)))even32++;
  }
  const result={chrome:browser.version(),count,alphaError,reconstructed,half,halfUp,even,even32,tally,bad};
  console.log(result);fs.writeFileSync(__dirname+'/../'+process.argv[2]+'.json',JSON.stringify(result,null,2)+'\n',{flag:'wx'});
 } finally {await browser.close()}
})().catch(e=>{console.error(e);process.exitCode=1});
