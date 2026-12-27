const fs=require('node:fs'),path=require('node:path'),assert=require('node:assert/strict'),crypto=require('node:crypto'),{pathToFileURL}=require('node:url');
const {chromium}=require('@playwright/test');
const [tag,bench]=process.argv.slice(2);
const base=path.resolve(__dirname,'..'),dist=path.resolve(base,'../../dist');
const html=path.join(dist,'samewave-'+tag+'-report.html');
const url=pathToFileURL(html).href;
const report={tag,bench,status:'RED',states:[],errors:[],external:[],htmlSHA256:crypto.createHash('sha256').update(fs.readFileSync(html)).digest('hex')};
const summary=JSON.parse(fs.readFileSync(path.join(base,'performance',bench,'summary.json')));
const movies={classic:[1280,768,36.566667],drag:[1600,940,8.8]};
(async()=>{
 const browser=await chromium.launch({headless:true,channel:'chrome'});
 try{
    report.chrome=browser.version();
    const page=await browser.newPage({offline:true,reducedMotion:'reduce'});
    page.on('pageerror',e=>report.errors.push(e.message));
    page.on('request',r=>{if(r.url()!==url&&!r.url().startsWith('data:'))report.external.push(r.url().slice(0,100))});
    for(const w of [1380,390]){
      await page.setViewportSize({width:w,height:w>600?1000:844});
      await page.goto(url,{timeout:120000});
      const btn=(id,v)=>page.locator('#'+id+' button[value="'+v+'"]');
      await page.waitForFunction(()=>document.querySelector('video').readyState>=2);
      assert.equal(await page.locator('video').evaluate(v=>v.paused),true);
      for(const shot of ['merged','park','bridge']){
        await btn('shots',shot).click();
        await page.locator('#screen').evaluate(el=>el.decode());
        assert.equal(await btn('shots',shot).getAttribute('aria-pressed'),'true');
        assert.ok(await page.locator('#screen').evaluate(el=>el.naturalWidth>300));
      }
      for(const [key,values]of Object.entries(movies)){
        await btn('movie',key).click();
        await page.waitForFunction(width=>{const v=document.querySelector('#film');return v.videoWidth===width&&v.readyState>=2},values[0]);
        const state=await page.locator('video').evaluate(async v=>{
           const paused=v.paused;v.currentTime=v.duration/3;
           await new Promise(resolve=>v.addEventListener('seeked',resolve,{once:true}));
           return [v.videoWidth,v.videoHeight,v.duration,paused,!!v.error];
        });
        assert.deepEqual(state.slice(0,2),values.slice(0,2));
        assert.ok(Math.abs(state[2]-values[2])<0.03&&state[3]&&!state[4]);
        report.states.push({w,key,state});
      }
      for(const [phase,k] of [['idle','idle'],['timer','countdown'],['active','openClose']]){
        await btn('phase',phase).click();
        assert.equal(await btn('phase',phase).getAttribute('aria-pressed'),'true');
        const rows=await page.locator('#usage tr').allTextContents();
        assert.equal(rows.length,3);
        for(const [i,item]of ['original','cpu','gpu'].entries())assert.ok(rows[i].includes(summary[item].phases[k].tree.privateMiB.median.toFixed(2)));
        report.states.push({w,phase});
      }
      assert.equal(await page.locator('#parity tr').count(),2);
      assert.equal(await page.locator('#latency tr').count(),3);
      const ok=await page.evaluate(()=>!(/NaN|Infinity|undefined/).test(document.body.innerText)&&document.documentElement.scrollWidth<=innerWidth);
      assert.ok(ok);
      for(const p of await page.locator('a').evaluateAll(items=>items.map(l=>l.getAttribute('href')))){
        assert.equal(path.basename(p),p);assert.ok(fs.statSync(path.join(dist,p)).isFile());
      }
      await page.evaluate(()=>scrollTo(0,0));
      await page.screenshot({path:path.join(base,'temp',tag+'-overview-'+w+'.png'),fullPage:true});
    }
    assert.equal(report.external.length,0);assert.equal(report.errors.length,0);
    report.status='PASS';
    fs.writeFileSync(path.join(base,tag+'-report-check.json'),JSON.stringify(report,null,2)+'\n',{flag:'wx'});
    console.log(report.status,report.states.length,report.htmlSHA256);
 }finally{await browser.close()}
})().catch(e=>{console.error(e);process.exitCode=1});
