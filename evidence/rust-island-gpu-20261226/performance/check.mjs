import {chromium} from '@playwright/test';
import {readFileSync,writeFileSync} from 'node:fs';
import {pathToFileURL} from 'node:url';
import {resolve,join} from 'node:path';
import {createHash} from 'node:crypto';
import assert from 'node:assert/strict';
const root=resolve(process.argv[2]);
const file=join(root,'comparison.html'), pageURL=pathToFileURL(file).href;
const data=JSON.parse(readFileSync(join(root,'summary.json'),'utf8'));
const browser=await chromium.launch({headless:true,channel:'chrome'});
try {
 const page=await browser.newPage({viewport:{width:1260,height:900},offline:true});
 const result={browser:browser.version(),sha256:createHash('sha256').update(readFileSync(file)).digest('hex'),external:[],errors:[],tests:[]};
 page.on('pageerror',e=>result.errors.push(e.message));
 page.on('request',r=>{if(r.url()!==pageURL)result.external.push(r.url())});
 await page.goto(pageURL);
 for(let width of [1260,390]){
  await page.setViewportSize({width,height:900});
  for(const phase of ['idle','countdown','openClose']){
    const btn=page.locator('button[value="'+phase+'"]');await btn.click();
    assert.equal(await btn.getAttribute('aria-pressed'),'true');
    assert.equal(await page.locator('#resources .bar').count(),18);
    assert.equal(await page.locator('#raw tr').count(),18);
    for(const client of ['original','cpu','gpu']){
      const v=await page.locator('#resources article:first-of-type .'+client+' strong').innerText();
      assert.equal(v,data[client].phases[phase].tree.privateMiB.median.toLocaleString('zh-CN',{minimumFractionDigits:2,maximumFractionDigits:2}));
    }
    for(const direction of ['close','open']){
      const button=page.locator('button[value="'+direction+'"]');
      await button.click();
      assert.equal(await button.getAttribute('aria-pressed'),'true');
      assert.equal(await page.locator('#motionFacts tr').count(),3);
      const check=await page.evaluate(()=>[document.documentElement.scrollWidth,innerWidth,!/NaN|undefined|Infinity/.test(document.body.innerText)]);
      assert.deepEqual(check,[width,width,true]);
      result.tests.push({width,phase,direction,ok:true});
    }
  }
  await page.evaluate(()=>scrollTo(0,0));
  await page.screenshot({path:join(root,'dashboard-'+width+'.png'),fullPage:true});
 }
 assert.deepEqual(result.external,[]);assert.deepEqual(result.errors,[]);
 writeFileSync(join(root,'viewer-check.json'),JSON.stringify(result,null,2)+'\n',{flag:'wx'});
 console.log('Dashboard',result.tests.length,'combinations verified');
} finally {await browser.close()}
