// Observe original React layout on a frozen, synthetic clock. This page never runs in the app.
import assert from 'node:assert/strict';
import {mkdirSync,writeFileSync,readFileSync,existsSync} from 'node:fs';
import {join} from 'node:path';
import {fileURLToPath} from 'node:url';
import {chromium} from '@playwright/test';
import {createServer} from 'vite';
import react from '@vitejs/plugin-react';
import {tracks} from '../../../scripts/rust-parity/tracks.mjs';
const dir=fileURLToPath(new URL('../temp/layout-'+process.argv[2]+'/',import.meta.url));
assert.ok(/^[a-z0-9-]+$/.test(process.argv[2]||'')&&!existsSync(dir));
mkdirSync(dir);
const viewport={width:768,height:900},epoch=1800000000000;
const grid={timer:[11,14,17,18,19,20,21,22,24,25,26,28,48],lab:[15,19,23,155,210,218,224,231,237,238,239,241,245,247,248,250,251,252,256,265,300],stack:[14,20,24,131,142,155,160,161,162,163,165,170,182,186,218,219,223],activity:[16,20,121,130,134,296,321,327,329,330,332,334,335,362],swipe:[10,55,84,85,86,94]};
const server=await createServer({configFile:false,plugins:[react()],define:{'import.meta.env.VITE_APP_TARGET':'"island"'},mode:'island',cacheDir:join(dir,'vite'),server:{host:'127.0.0.1',strictPort:false,watch:null,hmr:false},optimizeDeps:{entries:['scripts/rust-parity/index.html']}});
let browser;
try{
 await server.listen();
 browser=await chromium.launch({channel:'chrome',headless:true});
 for(const [name,poses] of Object.entries(grid)){
   const original=JSON.parse(readFileSync(new URL('../parity/temp/'+name+'/browser.json',import.meta.url)));
   const context=await browser.newContext({viewport,deviceScaleFactor:1,locale:'zh-CN',timezoneId:'Asia/Shanghai',reducedMotion:'reduce'});
   const page=await context.newPage(),session=await context.newCDPSession(page);
   const frames=[];
   let tree=[];
   session.on('LayerTree.layerTreeDidChange',ev=>{tree=ev.layers||[]});
   await session.send('LayerTree.enable');
   await session.send('Emulation.setDefaultBackgroundColorOverride',{color:{r:0,g:0,b:0,a:0}});
   await session.send('Animation.enable');
   await session.send('Animation.setPlaybackRate',{playbackRate:0});
   await page.clock.install({time:new Date(epoch-16000)});
   await page.clock.pauseAt(new Date(epoch));
   await page.goto(server.resolvedUrls.local[0]+'scripts/rust-parity/index.html');
   await page.evaluate(()=>document.fonts.ready.then(()=>true));
   const origin=await page.evaluate(()=>window.alignFrames());
   await page.clock.runFor(160-origin%16);
   const start=await page.evaluate(()=>performance.now());
   let index=0;
   loop:for(const {name:label,spec,ms} of tracks[name]){
     const wall=epoch+await page.evaluate(()=>performance.now())-start;
     await page.evaluate(s=>window.present(s),{...spec,wall});
     if (spec.pointer==='down'){await page.mouse.move(384,44);await page.mouse.down()}
     else if (spec.pointer==='up')await page.mouse.up();
     else if (typeof spec.pointer==='number'){await page.mouse.move(384+spec.pointer,44);await page.clock.runFor(16)}
     const offset=await page.evaluate(()=>performance.now())-start;
     const times=new Set([0,ms]);for(let i=16-offset%16;i<=ms;i+=16)times.add(i);
     if (spec.event==='enter')times.add(120);
     let prev=0;
     for(const time of [...times].sort((a,b)=>a-b)){
       if(time>prev)await page.clock.runFor(time-prev);
       prev=time;
       const probe=await page.evaluate(()=>window.probe(false));
       assert.equal(probe.now-start,offset+time);
       if(poses.includes(index)){
          assert.equal(original[index].now,probe.now-start,name+' '+index);
          assert.equal(original[index].filter,probe.filter,name+' '+index);
          assert.equal(original[index].scale,probe.scale,name+' '+index);
          const layers=await page.evaluate(()=>{
             const content=document.querySelector('.ci-content');
             return [content,...content.querySelectorAll('*')].map(el=>{
                const css=getComputedStyle(el),r=el.getBoundingClientRect();
                const attrs=['opacity','transform','transformOrigin','filter','willChange','translate','scale','position','overflow','fontSize','fontVariantNumeric','letterSpacing','strokeWidth'];
                const label=el.childElementCount?'':el.textContent;
                const run=[];
                if(label)for(const text of el.childNodes){
                  if(text.nodeType!==3)continue;
                  for(let k=0;k<text.length;k++){
                   const range=new Range();range.setStart(text,k);range.setEnd(text,k+1);
                   const b=range.getBoundingClientRect();run.push([b.x,b.y,b.width,b.height]);
                  }
                }
                return {type:el.localName,node:el.getAttribute('class'),label,run,x:r.x,y:r.y,w:r.width,h:r.height,
                  style:Object.fromEntries(attrs.map(k=>[k,css[k]]))};
             });
          });
          const png=await session.send('Page.captureScreenshot',{format:'png',optimizeForSpeed:true});
          writeFileSync(join(dir,name+'-'+index+'.png'),Buffer.from(png.data,'base64'),{flag:'wx'});
          frames.push({index,label,probe,layers,tree});
       }
       if(++index>Math.max(...poses))break loop;
     }
   }
   assert.equal(frames.length,poses.length);
   writeFileSync(join(dir,name+'.json'),JSON.stringify({version:browser.version(),frames}),'utf8');
   console.log(browser.version(),name,frames.length);
   await context.close();
 }
}finally{await browser?.close();await server.close()}
