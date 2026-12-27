// Open the single-file review offline and step across the two boundaries.
import assert from 'node:assert/strict';
import {chromium} from '@playwright/test';
import {pathToFileURL} from 'node:url';
import {readFileSync,writeFileSync} from 'node:fs';
import {createHash} from 'node:crypto';
const [input,output]=process.argv.slice(2);
const url=pathToFileURL(input).href;
const audit={sha256:createHash('sha256').update(readFileSync(input)).digest('hex'),errors:[],external:[],phases:[]};
const browser=await chromium.launch({channel:'chrome',headless:true});
try {
  const page=await browser.newPage({offline:true,viewport:{width:1440,height:900}});
  page.on('pageerror',e=>audit.errors.push(e.message));
  page.on('request',r=>{if(r.url()!==url && !r.url().startsWith('data:')) audit.external.push(r.url())});
  await page.goto(url,{timeout:120000});
  audit.total=await page.locator('#total').innerText();
  audit.summary=await page.locator('#scope').innerText();
  assert.match(audit.total,/1096 \/ 2279/);
  assert.match(audit.summary,/75 .*1096 \/ 2354/);
  for(const track of ['lab','reduced']){
    await page.locator('nav button[value="'+track+'"]').click();
    for(const stage of ['read','burn','done','collapse']){
      await page.locator('#stage').selectOption(stage);
      const info=await page.evaluate(async()=>{
        await Promise.all([...document.images].map(img=>img.decode()));
        return {label:document.querySelector('#label').textContent,time:document.querySelector('#time').textContent,
          metrics:document.querySelector('#metrics').textContent,
          framesLoaded:[...document.images].every(i=>i.src.startsWith('data:image/png;base64,') && i.naturalWidth>0)};
      });
      assert.equal(info.label.includes('允许像素差异'),stage==='burn');
      assert.ok(info.label.includes('-'+stage));
      assert.ok(info.framesLoaded);
      audit.phases.push({track,stage,...info});
    }
  }
  assert.deepEqual(audit.errors,[]);
  assert.deepEqual(audit.external,[]);
  writeFileSync(output,JSON.stringify({status:'PASS',...audit},null,2)+'\n',{flag:'wx'});
  console.log(audit.total,audit.summary,audit.phases.length);
} finally {await browser.close()}
