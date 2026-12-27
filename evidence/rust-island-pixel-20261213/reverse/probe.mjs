// Run from repository root after the island frontend is built.
// No hooks or style changes are installed in product code. Read GSAP's
// existing cache instead of getProperty(), which can itself parse transforms.
import {chromium} from '@playwright/test';
import {createServer} from 'vite';
import react from '@vitejs/plugin-react';
import {Worker} from 'node:worker_threads';
import {join,resolve} from 'node:path';
import {mkdirSync,readFileSync,writeFileSync} from 'node:fs';
import {createHash} from 'node:crypto';
import assert from 'node:assert/strict';
import {tracks} from '../../../scripts/rust-parity/tracks.mjs';

const out=resolve('evidence/rust-island-pixel-20261213/reverse');
const attempt=process.argv[2]||'capture';
assert.match(attempt,/^[a-z0-9-]+$/);
const tmp=join(out,'temp',attempt);
mkdirSync(join(out,'temp'),{recursive:true});
mkdirSync(tmp);
const server=attempt.startsWith('real')?null:await createServer({
  configFile:false,plugins:[react()],define:{'import.meta.env.VITE_APP_TARGET':'"island"'},
  mode:'island',cacheDir:join(tmp,'vite'),server:{host:'127.0.0.1',watch:null,hmr:false},
  optimizeDeps:{entries:['scripts/rust-parity/index.html','clinical.html']},
});
const production='http://127.0.0.1:17322/';
const save=(file,data)=>writeFileSync(file,JSON.stringify(data,null,2)+'\n',{flag:'wx'});
const viewport={width:768,height:900};
const sha=file=>createHash('sha256').update(readFileSync(file)).digest('hex');
const report={viewport,baseFiles:Object.fromEntries([
  'src/clinical/ClinicalIsland.tsx','src/clinical/useClinicalLayout.ts','src/clinical/clinical.css',
  'node_modules/gsap/src/CSSPlugin.js','scripts/rust-parity/tracks.mjs','dist/island/clinical.html',
].map(file=>[file,sha(file)])),cases:[]};
const inspect=()=>{
  const host=document.querySelector('.ci-host'), content=host.querySelector('.ci-content');
  const css=getComputedStyle(content), gsap=content._gsap;
  const box=content.getBoundingClientRect(),shell=host.getBoundingClientRect();
  const controls=[...content.querySelectorAll('button')].map(b=>{
    const {x,y,width,height}=b.getBoundingClientRect();
    const visible=document.elementFromPoint(x+width/2,y+height/2)?.closest('button')===b;
    return {name:b.getAttribute('aria-label'),x,y,visible,disabled:b.disabled};
  });
  return {
    now:performance.now(),target:host.dataset.targetSurface,presented:host.dataset.surface,
    phase:host.dataset.motionPhase,mode:host.parentElement.dataset.motion,connection:host.dataset.connection,
    timer:host.dataset.timerStatus,inert:content.inert,hostX:shell.x,hostW:shell.width,
    contentX:box.x,contentW:box.width,offset:box.x+box.width/2-(shell.x+shell.width/2),
    headerX:content.querySelector('header')?.getBoundingClientRect().x,
    inline:{translate:content.style.translate,transform:content.style.transform},
    computed:{translate:css.translate,transform:css.transform,opacity:css.opacity},
    gsap:gsap?{x:gsap.x,xPercent:gsap.xPercent,y:gsap.y,uncache:gsap.uncache}:null,
    controls,
  };
};

async function run(browser,name,source,method,first=112,reopen=96,control=false) {
  const fixture=source==='fixture';
  const route=fixture?server.resolvedUrls.local[0]+'scripts/rust-parity/index.html':
    (source==='built'?production:server.resolvedUrls.local[0])+'clinical.html?view=island';
  const context=await browser.newContext({viewport,locale:'zh-CN',timezoneId:'Asia/Shanghai',reducedMotion:'reduce'});
  const page=await context.newPage(),errors=[];
  page.on('pageerror',e=>errors.push(e.message));
  const samples=[];
  const test={name,source,method,route,first,reopen,control,samples};
  try {
    // Preference exists only in the new isolated temporary Chrome context.
    await page.addInitScript(()=>localStorage.setItem('samewave.motion-preference.v1','full'));
    await page.clock.install();
    await page.goto(route,{timeout:120000});
    if(fixture){
      const client=await context.newCDPSession(page);
      await client.send('Animation.enable');
      await client.send('Animation.setPlaybackRate',{playbackRate:0});
    }else{
      await page.locator('.ci-host[data-connection=online][data-motion-phase=settled]').waitFor({state:'attached'});
    }
    await page.evaluate(()=>document.fonts.ready.then(()=>true));
    await page.clock.pauseAt(await page.evaluate(()=>Date.now())+2000);
    const origin=await page.evaluate(f=>f?window.alignFrames():performance.now(),fixture);
    await page.clock.runFor(160-origin%16);
    const start=await page.evaluate(()=>performance.now());
    const snap=async label=>{
      if(fixture)await page.evaluate(()=>window.probe(false));
      const sample=await page.evaluate(inspect);
      assert.equal(sample.mode,'full');
      samples.push({...sample,label,now:sample.now-start});
      return sample;
    };
    const act=async (index,label)=>{
      const spec=tracks.reverse[index].spec;
      if(fixture)await page.evaluate(s=>window.present(s),spec);
      else if(method==='mouse') {
        const x=spec.surface==='rich'?384:700,y=spec.surface==='rich'?8:400;
        await page.mouse.click(x,y);
      } else {
        const health=await fetch(production+'api/health').then(r=>r.json());
        assert.equal(health.clients,1,'source no longer exclusive');
        const mode=spec.surface==='rich'?'timer':'compact';
        const req=await fetch(production+'api/push',{method:'POST',headers:{'content-type':'application/json'},body:JSON.stringify({type:'clinical:view',mode})});
        assert.equal(req.status,202);
      }
      await page.locator('.ci-host[data-target-surface='+spec.surface+']').waitFor({state:'attached'});
      await snap(label);
    };
    if(fixture)await act(0,'idle');else await snap('idle');
    await act(1,'expand');
    const advance=async(ms,label)=>{
      for(let i=0;i<ms;i+=16){
        await page.clock.runFor(Math.min(16,ms-i));
        await snap(i+16>=ms?label:'tick');
      }
    };
    await advance(first,'before-reverse');
    if(!control){
      await act(2,'reverse');
      await advance(reopen,'before-resume');
      await act(3,'resume');
    }
    await advance(1376,'settled');
    const last=samples.at(-1);
    assert.equal(last.phase,'settled');
    assert.equal(last.presented,'rich');
    await page.screenshot({path:join(tmp,name+'.png'),clip:{x:160,y:0,width:448,height:196}});
    if(!fixture){
      // The center of the ordinary start control in the normal timer layout.
      await page.mouse.click(470,128);
      await page.clock.runFor(32);
      test.afterStart=await snap('hit-start');
    }
    assert.deepEqual(errors,[]);
    save(join(tmp,name+'.json'),test);
    const result={...test,samples:samples.filter(s=>s.label!=='tick')};
    console.log(name,last.headerX,last.inline,last.gsap,'start:',test.afterStart?.timer);
    report.cases.push(result);
    save(join(tmp,'progress-'+name+'.json'),result);
  }catch(e){
    save(join(tmp,'error-'+name+'.json'),{...test,errors,error:String(e)});
    throw e;
  }finally{await context.close();}
}

// Additional check on the built product without installing any clock or
// animation overrides. Measure the actual intervals between pointer events.
async function realClock(browser,name,reverse) {
  const route=production+'clinical.html?view=island';
  const page=await browser.newPage({viewport,locale:'zh-CN',timezoneId:'Asia/Shanghai',reducedMotion:'reduce'});
  const samples=[],errors=[];
  try{
    page.on('pageerror',e=>errors.push(e.message));
    await page.addInitScript(()=>localStorage.setItem('samewave.motion-preference.v1','full'));
    await page.goto(route,{timeout:120000});
    await page.locator('.ci-host[data-connection=online][data-motion-phase=settled]').waitFor({state:'attached'});
    await page.evaluate(()=>{
      window.events=[];
      document.addEventListener('pointerup',e=>window.events.push({now:performance.now(),x:e.clientX,y:e.clientY}),true);
    });
    const snap=async label=>samples.push({...await page.evaluate(inspect),label});
    await snap('idle');
    await page.mouse.click(384,8);
    await page.waitForFunction(()=>document.querySelector('.ci-host').dataset.surface==='rich' && performance.now()-window.events[0].now>=112);
    await snap('opened');
    if(reverse){
      await page.mouse.click(700,400);
      await page.waitForFunction(()=>document.querySelector('.ci-host').dataset.targetSurface==='idle' && performance.now()-window.events[1].now>=96);
      await snap('before-resume');
      await page.mouse.click(384,8);
      await page.locator('.ci-host[data-target-surface=rich]').waitFor({state:'attached'});
      await snap('resume');
    }
    await page.locator('.ci-host[data-target-surface=rich]:is([data-motion-phase=settled],[data-motion-phase=failed])').waitFor({state:'attached'});
    await snap('settled');
    const settled=samples.at(-1);
    assert.equal(settled.phase,'settled');
    assert.equal(settled.mode,'full');
    await page.screenshot({path:join(out,name+'.png'),clip:{x:160,y:0,width:448,height:196}});
    await page.mouse.click(470,128);
    await snap('hit-start');
    assert.deepEqual(errors,[]);
    const clicks=await page.evaluate(()=>window.events);
    console.log(name,clicks,settled.headerX,settled.inline,'start:',samples.at(-1).timer);
    report.cases.push({name,source:'built',method:'mouse',clock:'real',route,clicks,samples});
  }catch(e){
    const current=await page.evaluate(inspect).catch(()=>null);
    save(join(tmp,'error-'+name+'.json'),{name,samples,current,errors,error:String(e)});
    throw e;
  }finally{await page.close();}
}

let browser,worker;
try {
  await server?.listen();
  // Production is compiled against port 17322. Require a fresh, owned
  // loopback listener. If binding fails, never connect to the occupant.
  worker=new Worker(new URL('../../../server/demo-server.mjs',import.meta.url),{
    stdout:true,stderr:true,env:{...process.env,ISLAND_DEMO_PORT:'17322',
      ISLAND_TEST_WEB_PORT:new URL(server?.resolvedUrls.local[0]??production).port},
  });
  await new Promise((ok,fail)=>{
    worker.stdout.on('data',s=>{if(String(s).includes('Samewave synthetic demo: '+production.slice(0,-1)))ok();});
    worker.stderr.on('data',s=>fail(new Error(String(s))));
    worker.once('exit',code=>fail(new Error('demo worker exited '+code)));
    worker.once('error',fail);
  });
  browser=await chromium.launch({channel:'chrome',headless:true});
  report.chrome=browser.version();
  if(attempt.startsWith('real')){
    await realClock(browser,attempt+'-normal',false);
    await realClock(browser,attempt+'-reverse',true);
  }else{
  await run(browser,'normal','built','mouse',112,96,true);
  await run(browser,'built-pointer','built','mouse');
  await run(browser,'built-experiment','built','source');
  await run(browser,'fixture','fixture','controller');
  await run(browser,'dev-pointer','dev','mouse');
  await run(browser,'dev-experiment','dev','source');
  await run(browser,'built-before-handoff','built','source',80);
  await run(browser,'built-after-settle','built','source',1376);
  }
  save(join(out,attempt+'.json'),report);
} finally {
  await browser?.close();
  await worker?.terminate();
  await server?.close();
}
