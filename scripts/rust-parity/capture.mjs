import {mkdirSync, writeFileSync, readFileSync} from 'node:fs';
import {join} from 'node:path';
import {createHash} from 'node:crypto';
import {execFileSync} from 'node:child_process';
import assert from 'node:assert/strict';
import {chromium} from '@playwright/test';
import {createServer} from 'vite';
import react from '@vitejs/plugin-react';
import {tracks} from './tracks.mjs';

const viewport = {width:768,height:900};
const epoch = 1800000000000;
const hash = bytes => createHash('sha256').update(bytes).digest('hex');
async function record(browser,url,name,path) {
  const context = await browser.newContext({
    viewport, deviceScaleFactor:1, locale:'zh-CN', timezoneId:'Asia/Shanghai', reducedMotion:'reduce',
  });
  const page = await context.newPage();
  const client = await context.newCDPSession(page);
  await client.send('Emulation.setDefaultBackgroundColorOverride',{color:{r:0,g:0,b:0,a:0}});
  await client.send('Animation.enable');
  await client.send('Animation.setPlaybackRate',{playbackRate:0});
  const errors = [];
  page.on('pageerror',e => errors.push(e.message));
  const reference = join(path,'reference');
  mkdirSync(reference,{recursive:true});
  try {
    // Install before importing either GSAP or React, and start on a 16 ms boundary.
    await page.clock.install({time:new Date(epoch-16000)});
    await page.clock.pauseAt(new Date(epoch));
    await page.goto(url+'scripts/rust-parity/index.html');
    await page.evaluate(() => document.fonts.ready.then(()=>true));
    assert.equal(await page.evaluate(()=>typeof window.present),'function',errors.join('\n'));
    // A new document's performance.timeOrigin depends on navigation time,
    // even when Date.now() is paused. Start only at a verified rAF boundary.
    const origin = await page.evaluate(()=>window.alignFrames());
    await page.clock.runFor(160-origin%16);
    const start = await page.evaluate(()=>performance.now());
    assert.equal(await page.evaluate(()=>window.lastFrame),start);
    const frames = [], original = [], steps = [];
    const keys = new Map();
    let stage = null, stageAt = 0;
    for (const {name:label,spec,ms} of tracks[name]) {
      const wall = epoch + await page.evaluate(()=>performance.now()) - start;
      const {contentKey,...input} = await page.evaluate(s=>window.present(s),{...spec,wall});
      if (!keys.has(contentKey)) keys.set(contentKey,keys.size+1);
      const key = keys.get(contentKey);
      if (spec.pointer === 'down') {
        await page.mouse.move(384,44);
        await page.mouse.down();
      } else if (spec.pointer === 'up') await page.mouse.up();
      else if (typeof spec.pointer === 'number') {
        await page.mouse.move(384+spec.pointer,44);
        // The existing hook queues the new drag target on the next rAF.
        await page.clock.runFor(16);
      }
      // Keep the last pose of one step and the new event at the same timestamp.
      // Motion.update receives both in order. Include sub-frame JS deadlines.
      const offset = await page.evaluate(()=>performance.now()) - start;
      if (input.lab !== stage) {
        stage = input.lab;
        stageAt = offset;
      }
      input.state.motionPreference = 'full';
      input.state.wall = wall;
      input.state.lab.stageAt = stageAt;
      const times = new Set([0,ms]);
      for (let i=16-offset%16;i<=ms;i+=16) times.add(i);
      if (spec.event==='enter') times.add(120);
      let prev = 0;
      for (const time of [...times].sort((a,b)=>a-b)) {
        if (time>prev) await page.clock.runFor(time-prev);
        prev = time;
        const probe = await page.evaluate(boxes=>window.probe(boxes),time===ms);
        const now = probe.now - start;
        assert.equal(now,offset+time);
        probe.raf -= start;
        assert.equal(probe.raf,Math.floor(now/16)*16);
        const id = String(frames.length).padStart(4,'0')+'-'+label;
        assert.equal(probe.target,input.surface==='lab-alert'?'alert':input.surface,id);
        assert.equal(probe.reduced,input.reduced,id);
        assert.ok(probe.width>0 && probe.height>0 && probe.phase!=='failed',id);
        if (spec.event==='enter' && time>=120) assert.equal(probe.peek,true,id);
        if (spec.event==='leave' && time>=96) assert.equal(probe.peek,false,id);
        if (spec.dragging && time>=32) assert.ok(probe.x+probe.width/2>390,id);
        const frame = {id,now,key,...input,peek:probe.peek};
        const shot = await client.send('Page.captureScreenshot',{format:'png',optimizeForSpeed:true});
        const png = Buffer.from(shot.data,'base64');
        writeFileSync(join(reference,id+'.png'),png);
        assert.deepEqual(errors,[],id);
        frames.push(frame);
        original.push({id,...probe,now,sha256:hash(png)});
        if (time===ms) steps.push({name:label,id,phase:probe.phase,mode:probe.mode,width:probe.width,height:probe.height});
      }
    }
    const data = JSON.stringify({...viewport,scale:1,frames});
    writeFileSync(join(path,'timeline.json'),data);
    writeFileSync(join(path,'browser.json'),JSON.stringify(original,null,2));
    return {name,frames:frames.length,steps,timeline:hash(data),reference:hash(original.map(x=>x.sha256).join(''))};
  } finally {
    await context.close();
  }
}

export async function capture(directory,names) {
  mkdirSync(directory,{recursive:true});
  mkdirSync(join(directory,'temp'));
  const server = await createServer({
    configFile:false,plugins:[react()],define:{'import.meta.env.VITE_APP_TARGET':'"island"'},
    mode:'island',cacheDir:join(directory,'temp','vite'),
    server:{host:'127.0.0.1',strictPort:false,watch:null,hmr:false},
    optimizeDeps:{entries:['scripts/rust-parity/index.html']},
  });
  let browser;
  try {
    await server.listen();
    browser = await chromium.launch({channel:'chrome',headless:true});
    const files = execFileSync('git',['ls-files','src/clinical','shared','src/lib/bridge.ts','package-lock.json'],{encoding:'utf8'}).trim().split(/\r?\n/);
    const manifest = {
      commit:execFileSync('git',['rev-parse','HEAD'],{encoding:'utf8'}).trim(),
      sha256:Object.fromEntries(files.map(file=>[file,hash(readFileSync(file))])),
      chrome:browser.version(),node:process.version,viewport,scale:1,timezone:'Asia/Shanghai',
      preference:'full',media:'reduce',shadow:'separate native window excluded',tracks:[],
    };
    for (const name of names) {
      console.log('Capturing',name);
      const track = await record(browser,server.resolvedUrls.local[0],name,join(directory,'temp',name));
      manifest.tracks.push(track);
      console.log(name,track.frames,'frames',track.reference);
      writeFileSync(join(directory,'capture.json'),JSON.stringify(manifest,null,2)+'\n');
    }
  } finally {
    await browser?.close();
    await server.close();
  }
}
