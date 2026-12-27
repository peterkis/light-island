// Offline interactive smoke + labelled sample sheet. Uses the unmodified
// comparison strips, at one CSS pixel per source pixel.
import {chromium} from '@playwright/test';
import assert from 'node:assert/strict';
import {pathToFileURL} from 'node:url';
import {join} from 'node:path';
import {readFileSync,writeFileSync} from 'node:fs';

export async function review(path,run) {
  assert.match(run,/^run-[\dTZ-]+$/);
  const root=join(path,'temp',run);
  const result=JSON.parse(readFileSync(join(path,run+'.json'),'utf8'));
  const browser=await chromium.launch({channel:'chrome',headless:true});
  try {
    const page=await browser.newPage({offline:true,viewport:{width:1352,height:860},deviceScaleFactor:1});
    const errors=[],tested=[];
    page.on('request',r=>{if (!r.url().startsWith('file:///')) errors.push(r.url());});
    page.on('pageerror',e=>errors.push(e.message));
    await page.goto(pathToFileURL(join(root,'viewer.html')).href);
    const verifyImages=()=>page.evaluate(()=>Promise.all([...document.images].map(img=>img.decode())));
    assert.equal(await page.locator('nav button').count(),result.tracks.length);
    for (const {name} of result.tracks) {
      assert.match(name,/^[a-z0-9-]+$/);
      await page.locator('nav button[value='+name+']').click();
      const slider=page.locator('#slider');
      const {x,y,width,height}=await slider.boundingBox();
      await page.mouse.move(x+8,y+height/2);
      await page.mouse.down();
      await page.mouse.move(x+width*.75,y+height/2,{steps:5});
      await page.mouse.up();
      const value=Number(await slider.inputValue());
      assert.ok(value>0,name+' slider');
      await verifyImages();
      await page.locator('#prev').click();
      assert.equal(Number(await slider.inputValue()),value-1);
      await page.locator('#next').click();
      assert.equal(Number(await slider.inputValue()),value);
      await page.locator('#last').click();
      await verifyImages();
      await page.locator('#worst').click();
      await verifyImages();
      const original=JSON.parse(readFileSync(join(path,'temp',name,'browser.json'),'utf8'));
      const geometry=JSON.parse(readFileSync(join(root,name,'geometry.json'),'utf8'));
      const origins={sampled:0,different:0,maxAbsX:0,maxAbsY:0};
      for (const [i,{id,origin}] of geometry.entries()) {
        assert.equal(id,original[i].id);
        if (!origin) continue;
        const x=Math.abs(origin[0]-original[i].x),y=Math.abs(origin[1]-original[i].top);
        origins.sampled++;
        if (x || y) origins.different++;
        origins.maxAbsX=Math.max(origins.maxAbsX,x);
        origins.maxAbsY=Math.max(origins.maxAbsY,y);
      }
      tested.push({name,draggedTo:value,origins});
    }
    await page.evaluate(async()=>{
      const sample=(name,phase,kind,label)=>{
        const t=data.tracks.find(track=>track.name===name);
        if(!t)return '';
        const id=t.steps.find(s=>s.label===phase)[kind];
        const frame=t.frames.find(f=>f.id===id);
        const start=t.frames.find(f=>f.id.slice(5)===phase).now;
        const text=label+'　'+(frame.now-start)+' ms　·　差异 '+frame.changed.toLocaleString('zh-CN')+' 像素';
        const src=name+'/'+id+'-comparison.png';
        return '<section><h2>'+text+'</h2><div class="row">'+
          [0,1,2].map(i=>'<div><img data-col="'+i+'" src="'+src+'"></div>').join('')+'</div></section>';
      };
      const n=data.summary;
      document.body.innerHTML='<header><h1>同频灵动岛 · 逐帧对照</h1><span>'+n.frames+
        ' 帧　·　宽高一致 '+(n.frames-n.sizeMismatches)+' 帧　·　RGBA 完全一致 '+n.exact+' 帧</span></header>'+
        '<div class="labels"><b>原版 · Chrome</b><b>Rust · 原生渲染</b><b>逐像素差异</b></div>'+
        sample('timer','idle','last','静默')+
        sample('timer','expand','last','展开计时')+
        sample('activity','split','worst','分裂 · 差异最多帧')+
        sample('lab','summary','last','检验摘要 · 合成数据')+
        '<footer>灰底展示透明区域。右列仅标出不同像素，青色为透明度，品红为 RGB，白色为两者同时变化。完整画布 768 × 900，不含独立阴影窗口。</footer>';
      const style=document.createElement('style');
      style.textContent='body{padding:16px 28px;background:#181818} header{margin-bottom:16px}'+
        '.row,.labels{display:grid;grid-template-columns:repeat(3,1fr);text-align:center}'+
        '.labels{padding:8px 0;background:#323233;color:#eee;font-size:16px}'+
        'h2{font-size:14px;color:#d5d6d8;font-weight:500;margin:8px 0}'+
        '.row>div{display:flex;overflow:hidden;background:#cdcdcd;align-items:flex-start}'+
        '.row>div:last-child{background:#181818}.row img{flex:none;width:auto}footer{margin-top:12px}';
      document.head.append(style);
      for(const img of document.images){
        await img.decode();
        const col=Number(img.dataset.col),width=img.naturalWidth/3;
        const offset=Math.floor((img.parentElement.clientWidth-width)/2);
        img.style.transform='translateX('+(offset-col*width)+'px)';
        img.style.clipPath='inset(0 '+((2-col)*width)+'px 0 '+(col*width)+'px)';
      }
    });
    assert.deepEqual(errors,[]);
    const poster=join(path,run+'-comparison.png');
    writeFileSync(poster,await page.locator('body').screenshot(),{flag:'wx'});
    writeFileSync(join(root,'viewer-check.json'),JSON.stringify({chrome:browser.version(),offline:true,tested,errors},null,2),{flag:'wx'});
    console.log('Offline review passed for',tested.length,'tracks',poster);
  } finally {
    await browser.close();
  }
}
