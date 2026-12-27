// Synthetic CSS progression. No interface screenshot or recorded keyframe is an input.
const path=require('node:path'),fs=require('node:fs'),{chromium}=require('@playwright/test');
const output=path.join(__dirname,'../temp/check-'+process.argv[2]);
if(!/^[a-z0-9-]+$/.test(process.argv[2]||'')||fs.existsSync(output))throw Error('New data only');
const sizes=[22,24,28,34,44],columns=22,step=56,end=220;
const viewport={width:step*columns,height:step*Math.ceil(sizes.length*end/columns)};
(async()=>{
 fs.mkdirSync(output);
 const browser=await chromium.launch({channel:'chrome',headless:true});
 try {
  const page=await browser.newPage({viewport,deviceScaleFactor:1,offline:true});
  await page.setContent('<style>body{margin:0;background:black}svg{position:absolute;stroke:#30d158;stroke-dasharray:30;animation:complete .45s .2s both paused;stroke-width:2;stroke-linejoin:round;stroke-linecap:round;fill:none}@keyframes complete{from{stroke-dashoffset:30}to{stroke-dashoffset:0}}</style>');
  const checks=await page.evaluate(({sizes,columns,step,end})=>{
    const parts=[],out=[];
    for(const size of sizes)for(let ms=1;ms<=end;ms++){
      const i=out.length,x=(i%columns)*step+(step-size)/2,y=Math.floor(i/columns)*step+(step-size)/2;
      parts.push('<svg viewBox="0 0 24 24" width="'+size+'" height="'+size+'" style="left:'+x+'px;top:'+y+'px"><path d="M20 6 9 17l-5-5"></path></svg>');
      out.push({size,ms,x,y});
    }
    document.body.insertAdjacentHTML('beforeend',parts.join(''));
    const el=Array.from(document.querySelectorAll('svg'));
    const anims=el.map(e=>e.getAnimations()[0]);
    for(let i=0;i<out.length;i++)anims[i].currentTime=200+out[i].ms;
    for(let i=0;i<out.length;i++)out[i].offset=parseFloat(getComputedStyle(el[i]).strokeDashoffset);
    return out;
  },{sizes,columns,step,end});
  await page.screenshot({path:path.join(output,'paths.png')});
  fs.writeFileSync(path.join(output,'cases.json'),JSON.stringify({version:browser.version(),checks},null,1),{flag:'wx'});
  console.log(checks.length,checks[151],checks[183]);
 }finally{await browser.close()}
})().catch(e=>{console.error(e);process.exitCode=1});
