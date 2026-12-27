// Verify the exported file with the browser offline. Only the HTML file and
// the embedded images are allowed, even if the source PNGs are still on disk.
import assert from 'node:assert/strict';
import {createHash} from 'node:crypto';
import {existsSync,readFileSync,writeFileSync} from 'node:fs';
import {pathToFileURL} from 'node:url';
import {chromium} from '@playwright/test';

const [file,report,...extra]=process.argv.slice(2);
assert.ok(file && report && !extra.length,'Expected <export.html> <new-report.json>');
assert.ok(!existsSync(report),'Refusing to overwrite '+report);
const url=pathToFileURL(file).href;
const result={
  htmlSha256:createHash('sha256').update(readFileSync(file)).digest('hex'),
  status:'RED',network:[],errors:[],samples:[],
};
const browser=await chromium.launch({channel:'chrome',headless:true});
try {
  result.browser=browser.version();
  const page=await browser.newPage({offline:true,viewport:{width:1440,height:860}});
  page.on('pageerror',error=>result.errors.push(error.message));
  page.on('request',request=>{
    const path=request.url();
    if (path!==url && !path.startsWith('data:')) result.network.push(path.slice(0,100));
  });
  await page.goto(url,{timeout:120000});
  const tabs=page.locator('nav button'), slider=page.locator('#slider');
  const count=await tabs.count();
  assert.ok(count>0);
  let playable=-1;
  for (let i=0;i<count;i++) {
    const tab=tabs.nth(i);
    await tab.click();
    const track=await tab.getAttribute('value');
    const max=Number(await slider.getAttribute('max'));
    assert.ok(track && Number.isInteger(max) && max>=0);
    if (max>=2 && playable===-1) playable=i;
    const frames=[];
    for (const index of new Set([0,Math.floor(max/2),max])) {
      await slider.evaluate((element,n)=>{
        element.value=n;
        element.dispatchEvent(new Event('input'));
      },index);
      const frame=await page.evaluate(async()=>{
        const images=Array.from(document.images);
        await Promise.all(images.map(image=>image.decode()));
        return {
          time:document.querySelector('#time').textContent,
          embedded:images.length>0 && images.every(image=>
            image.src.startsWith('data:image/png;base64,') && image.naturalWidth>0),
        };
      });
      assert.ok(frame.embedded,track+' frame '+index);
      assert.ok(frame.time.startsWith((index+1)+' / '+(max+1)));
      frames.push(frame.time);
    }
    result.samples.push({track,frames});
  }
  if (playable>=0) {
    await tabs.nth(playable).click();
    await slider.evaluate(element=>{
      element.value=0;
      element.dispatchEvent(new Event('input'));
    });
    await page.locator('#play').click();
    await page.waitForFunction(()=>Number(document.querySelector('#slider').value)>1);
    await page.locator('#play').click();
  }
  assert.deepEqual(result.errors,[]);
  assert.deepEqual(result.network,[]);
  result.status='PASS';
} finally {
  await browser.close();
  writeFileSync(report,JSON.stringify(result,null,2)+'\n',{flag:'wx'});
  console.log(result.status,result.samples.length);
}
