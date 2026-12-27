const fs=require('fs'),assert=require('node:assert/strict'),path=require('path'),{pathToFileURL}=require('url');
const {chromium}=require('@playwright/test');
const target=path.resolve(__dirname,'..'),tag=process.argv[2];
const url=pathToFileURL(path.resolve(target,'../../dist/samewave-'+tag+'-effects.html')).href;
const audit={tag,states:[],errors:[],external:[]};
(async()=>{
 const browser=await chromium.launch({headless:true,channel:'chrome'});
 try{
  const page=await browser.newPage({offline:true});
  audit.chrome=browser.version();
  page.on('pageerror',e=>audit.errors.push(e.message));
  page.on('request',q=>{if(q.url()!==url&&!q.url().startsWith('data:'))audit.external.push(q.url())});
  await page.goto(url);
  for(let w of [1320,390]){
   await page.setViewportSize({width:w,height:w<700?900:880});
   for(let i=0;i<7;i++){
     await page.locator('nav button').nth(i).click();
     await page.waitForFunction(()=>!document.getElementById('play').disabled);
     const state=await page.evaluate(()=>{
       const sizes=[...document.querySelectorAll('canvas')].filter(c=>c.offsetWidth).map(c=>[c.width,c.height,c.offsetWidth,c.offsetHeight,c.getContext('2d').getImageData(0,0,c.width,c.height).data.some(n=>n!==0)]);
       return {w:innerWidth,scroll:document.body.scrollWidth,chapter:document.querySelector('nav [aria-pressed=true]').innerText,position:document.querySelector('#timeline').valueAsNumber,sizes}
     });
     assert.equal(state.w,state.scroll);
     assert.ok(state.sizes.every(s=>s[4]));audit.states.push(state);
     if(i===0 || i===2 || (w>700&&i===6)){
        await page.evaluate(()=>scrollTo(0,0));
        await page.screenshot({path:path.resolve(target,'temp',tag+'-effects-'+w+'-'+i+'.png'),fullPage:true});
     }
     await page.locator('#next').click();assert.equal(+(await page.locator('#timeline').inputValue()),state.position+1);
     await page.locator('#prev').click();assert.equal(+(await page.locator('#timeline').inputValue()),state.position);
     if(i<2){
        await page.getByRole('button',{name:'液桥',exact:true}).click();
        assert.equal(await page.locator('#timeline').inputValue(),'187');
        await page.getByRole('button',{name:'合拢',exact:true}).click();
        assert.equal(await page.locator('#timeline').inputValue(),'0');
     }
     await page.locator('#speed').selectOption('1');
     await page.locator('#play').click();await page.waitForFunction(()=>document.getElementById('play').innerText==='重播');
     await page.locator('#theme').click();
   }
  }
  assert.deepEqual(audit.errors,[]);assert.deepEqual(audit.external,[]);
  fs.writeFileSync(path.join(target,tag+'-effects-check.json'),JSON.stringify(audit,null,2)+'\n',{flag:'wx'});
  console.log(audit.states.length,'states',audit.chrome,'network',audit.external.length,'errors',audit.errors.length);
 }finally{await browser.close()}
})().catch(e=>{console.error(e);process.exitCode=1});
