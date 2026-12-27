// Exercise the offline report only. No application or user browser profile.
import {chromium} from '@playwright/test';
import {readFileSync, writeFileSync, existsSync} from 'node:fs';
import {resolve,join} from 'node:path';
import {pathToFileURL} from 'node:url';
import {createHash} from 'node:crypto';
import assert from 'node:assert/strict';
const dir=resolve(process.argv[2]),file=join(dir,'comparison.html');
const expected=JSON.parse(readFileSync(join(dir,'summary.json'),'utf8'));
assert.ok(!existsSync(join(dir,'report-check.json')));
const result={status:'RED',sha256:createHash('sha256').update(readFileSync(file)).digest('hex'),screens:[]};
const browser=await chromium.launch({channel:'chrome',headless:true,args:['--disable-background-networking']});
try{
  result.browser=browser.version();
  for(const [width,height] of [[1280,900],[390,844],[350,820]]){
    const page=await browser.newPage({viewport:{width,height},offline:true});
    const errors=[];
    page.on('pageerror',e=>errors.push(e.message));
    page.on('request',req=>{if(!req.url().startsWith('file:'))errors.push('External request')});
    await page.goto(pathToFileURL(file).href);
    assert.deepEqual(errors,[]);
    assert.equal(await page.locator('#common .line').count(),4);
    assert.equal(await page.locator('#bars .line').count(),8);
    assert.equal(await page.locator('#latency tbody tr').count(),4);
    assert.equal(await page.locator('#motion tbody tr').count(),4);
    assert.ok(await page.evaluate(()=>document.documentElement.scrollWidth<=innerWidth));
    assert.ok(await page.evaluate(()=>Array.from(document.querySelectorAll('.table')).every(t=>t.scrollWidth<=t.clientWidth+1)));
    if(width<720)assert.ok(await page.evaluate(()=>Array.from(document.querySelectorAll('.table td')).every(t=>t.dataset.label)));
    const shot='comparison-'+width+'.png';
    await page.screenshot({path:join(dir,shot),fullPage:true});
    for(const [i,k] of ['idle','openClose','countdown'].entries()){
      await page.locator('#phase button').nth(i).click();
      for(const [metric,n] of Object.entries({private:2,ws:2,cpuMachine:3,gpu:3,shared:2,gpuCommitted:2,dedicated:2})){
        await page.selectOption('#metric',metric);
        const text=await page.locator('#common .value').last().textContent();
        assert.ok(text.startsWith(expected.common.hybrid.phases[k][metric].median.toFixed(n)+' '));
      }
    }
    for(const [i,k] of ['both','ask','reports'].entries()){
      await page.locator('#tool button').nth(i).click();
      for(const percentile of ['p95','median']){
        await page.selectOption('#percentile',percentile);
        const actual=await page.locator('#latency tbody tr').nth(1).locator('td').nth(2).textContent();
        assert.equal(actual,expected.helper.gpu.latency.warm[k].committedMs[percentile].toFixed(2));
      }
    }
    for(const [i,k] of ['gpu','cpu'].entries()){
      await page.locator('#backend button').nth(i).click();
      await page.selectOption('#resource','ws');
      const text=await page.locator('#bars .value').last().textContent();
      assert.equal(text,expected.helper[k].phases.afterExit.ws.toFixed(2)+' MiB');
    }
    await page.locator('summary').click();
    assert.ok(await page.locator('#hashes').textContent().then(s=>s.includes(expected.executables.helper)));
    assert.deepEqual(errors,[]);
    result.screens.push({width,height,shot});
    await page.close();
  }
  result.status='PASS';
}finally{
  await browser.close();
  writeFileSync(join(dir,'report-check.json'),JSON.stringify(result,null,2)+'\n',{flag:'wx'});
}
console.log(result.status,result.browser);
