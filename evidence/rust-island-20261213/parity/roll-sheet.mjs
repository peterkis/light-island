// Display every timer sample at its native size without resampling the crop.
import assert from 'node:assert/strict';
import {join} from 'node:path';
import {readFileSync,writeFileSync} from 'node:fs';
import {chromium} from '@playwright/test';
const [dir,run]=process.argv.slice(2);
assert.match(run,/^run-[\dTZ-]+$/);
const load=p=>JSON.parse(readFileSync(p,'utf8'));
const report=load(join(dir,run+'-roll.json'));
const frames=load(join(dir,'temp/timer/browser.json'));
const samples=report.frames.map(({id,regions})=>{
  assert.match(id,/^\d{4}-roll$/);
  const {current,bounds}=regions[0];
  assert.deepEqual(bounds,[[282,45,366,85]]);
  return {id,now:frames.find(f=>f.id===id).now,changed:current.changed};
});
assert.equal(samples.length,16);
const browser=await chromium.launch({channel:'chrome',headless:true});
try {
  const page=await browser.newPage({viewport:{width:1112,height:540},deviceScaleFactor:1,offline:true});
  const rows=[samples.slice(0,8),samples.slice(8)].map(block=>{
    const row=(label,body)=>'<b>'+label+'</b>'+block.map(f=>'<div>'+body(f)+'</div>').join('');
    const images=prefix=>f=>{
      const png=readFileSync(join(dir,'temp',prefix,f.id+'.png')).toString('base64');
      return '<figure><img src="data:image/png;base64,'+png+'"></figure>';
    };
    return '<section>'+row('相对时间',f=>f.now-samples[0].now+' ms')+
      row('原版',images('timer/reference'))+row('Rust',images(run+'/timer'))+
      row('不同像素',f=>'<strong>'+f.changed+'</strong>')+'</section>';
  }).join('');
  const count=samples.filter(f=>f.changed===0).length;
  await page.setContent(`<!doctype html><html lang="zh-CN"><meta charset=utf-8>
    <style>
    body {margin:0;padding:24px 28px;background:#181818;color:#aeb4bb;font:14px/1.4 "Segoe UI","Microsoft YaHei UI",sans-serif;font-variant-numeric:tabular-nums}
    h1{display:flex;justify-content:space-between;align-items:center;font-weight:600;color:white;font-size:23px;margin:0 0 20px}
    span{font-size:16px;font-weight:400}section{display:grid;grid-template-columns:96px repeat(8,120px);row-gap:8px;padding:12px 0;border-top:1px solid #3c3e40;align-items:center}
    b{font-weight:500;color:#dedede}div{text-align:center}strong{color:#fff}
    figure{background:black;width:85px;height:41px;overflow:hidden;margin:auto}
    img{display:block;transform:translate(-282px,-45px)}
    footer{border-top:1px solid #3c3e40;padding-top:12px}
    </style>
    <h1>计时数字 · 25:00 → 24:59<span>局部 RGBA 全等　${count} / 16 帧</span></h1>
    ${rows}
    <footer>按 16 ms 虚拟时钟采样。每帧仅比较 85 × 41 像素的数字区域，坐标为 x 282–366、y 45–85，未缩放。此处不含外壳、按钮及其他文字。</footer></html>`);
  await page.evaluate(()=>Promise.all([...document.images].map(img=>img.decode())));
  const output=join(dir,run+'-roll.png');
  writeFileSync(output,await page.locator('body').screenshot(),{flag:'wx'});
  console.log(output);
} finally {
  await browser.close();
}
