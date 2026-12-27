// Offline asset export for symbols whose antialiasing changes after a
// translated layer becomes stationary. Inputs are isolated SVGs only.
import assert from 'node:assert/strict';
import {createRequire} from 'node:module';
import {readFileSync,writeFileSync} from 'node:fs';
import {chromium} from '@playwright/test';

const {PNG}=createRequire(import.meta.url)('playwright-core/lib/utilsBundle');

// Compare against the direct SVG export, so the application only needs
// variants with genuinely different coverage.
function directSymbols(assets) {
  const result=new Map();
  for(const name of ['lucide','source-marks']){
    const png=PNG.sync.read(readFileSync(new URL(name+'.png',assets)));
    const rows=JSON.parse(readFileSync(new URL(name+'.json',assets),'utf8'));
    for(const [symbol,size,color,stroke,layers] of rows){
      if(layers.length!==1)continue;
      const [[x,y]]=layers;
      const tile=new PNG({width:size,height:size});
      PNG.bitblt(png,tile,x,y,size,size,0,0);
      result.set([symbol,size,color,stroke].join('/'),tile.data);
    }
  }
  return result;
}

async function rasterize(phase,jobs) {
  const browser=await chromium.launch({channel:'chrome',headless:true});
  try{
    const page=await browser.newPage({offline:true,deviceScaleFactor:1});
    // The cache key retains the fractional part to eight fixed-point bits.
    // Both near-axis samples share the integral key after the transform clears.
    // The last full-scale translation step of the content ease-out is
    // 0.0033 DIP on the 16 ms clock. One 16.16 unit distinguishes a
    // transformed panel origin from a vertically translated scroller.
    return await page.evaluate(async({jobs,dx,dy})=>{
      const c=document.createElement('canvas');
      c.width=c.height=512;
      const ctx=c.getContext('2d');
      const image=async svg=>{
        const img=new Image();
        img.src='data:image/svg+xml;charset=utf-8,'+encodeURIComponent(svg);
        await img.decode();
        return img;
      };
      const batches=[];
      for(let first=0;first<jobs.length;first+=32) {
        const batch=jobs.slice(first,first+32);
        for(const record of batch){
          record.symbol=await image(record.icon);
          if(record.background)record.plate=await image(record.background);
        }
        ctx.setTransform(1,0,0,1,dx,dy);
        for(let i=0;i<batch.length;i++){
          const {symbol,pad}=batch[i];
          ctx.drawImage(symbol,64*(i%4)+pad,64*Math.floor(i/4)+pad);
        }
        // Flush the initial draw before clearing the surface. Only the
        // second render contributes pixels to the exported symbols.
        c.toDataURL();
        ctx.resetTransform();
        ctx.clearRect(0,0,c.width,c.height);
        for(let i=0;i<batch.length;i++){
          const {symbol,pad,plate}=batch[i];
          const x=64*(i%4),y=64*Math.floor(i/4);
          if(plate)ctx.drawImage(plate,x,y);
          ctx.drawImage(symbol,x+pad,y+pad);
        }
        batches.push(c.toDataURL().split(',')[1]);
        ctx.clearRect(0,0,c.width,c.height);
      }
      return batches;
    },{jobs,dx:phase==='panel'?1/65536:0,dy:0.0033});
  } finally {await browser.close()}
}

export async function exportIconPhases(assets,marks,tiles,ring){
  await exportMenuArrow(assets);
  await labSymbol(assets,tiles.find(t=>t.name==='flask-conical' && t.size===12 && t.color==='ffffffff').svg);
  const direct=directSymbols(assets);
  const symbols=[];
  for(const phase of ['vertical','panel']){
    const jobs=[];
    for(const card of marks){
      if(card.size!==(phase==='vertical'?44:52))continue;
      const {size,name,background,icon,pad}=card;
      const color=Number.parseInt(card.color,16);
      jobs.push({name,size,color,background,icon,pad,stroke:7});
      if(phase==='panel'){
        const glyph=tiles.find(t=>t.name===name && t.color===card.color && t.size===20);
        assert.ok(glyph);
        jobs.push({name,size:20,color,icon:glyph.svg,pad:0,stroke:7});
      }
    }
    jobs.push({name:phase==='panel'?'timer-panel':'timer-scroll',size:52,
      color:0xff9f0aff,icon:ring,pad:0,stroke:10});
    const images=await rasterize(phase,jobs);
    const sheets=images.map(s=>PNG.sync.read(Buffer.from(s,'base64')));
    for(const [i,{name,size,color,stroke}] of jobs.entries()){
      const src=sheets[Math.floor(i/32)];
      const tile=new PNG({width:size,height:size});
      PNG.bitblt(src,tile,64*(i%4),64*Math.floor(i%32/4),size,size,0,0);
      const key=[name,size,color,stroke].join('/');
      if(direct.get(key)?.equals(tile.data))continue;
      symbols.push({name,size,color,stroke,tile});
    }
  }
  let x=0,y=0,height=0;
  const rows=[],width=512;
  for(const s of symbols.sort((a,b)=>a.size-b.size)){
    if(x+s.size>width){x=0;y=height+1}
    rows.push([s.name,s.size,s.color,s.stroke,[[x,y]]]);
    x+=s.size+1;
    height=Math.max(y+s.size,height);
  }
  const sheet=new PNG({width,height});
  sheet.data.fill(0);
  for(const [i,t] of symbols.entries()){
    const [[tx,ty]]=rows[i][4];
    PNG.bitblt(t.tile,sheet,0,0,t.size,t.size,tx,ty);
  }
  assert.equal(new Set(rows.map(v=>v.slice(0,4).join('/'))).size,rows.length);
  writeFileSync(new URL('settled.png',assets),PNG.sync.write(sheet));
  writeFileSync(new URL('settled.json',assets),'[\n'+rows.map(r=>'  '+JSON.stringify(r)).join(',\n')+'\n]\n');
  console.log(symbols.length,'additional symbols after translation');
}

// Same flat-cap, mitered menu chevron as Canvas::menu_arrow. Draw the
// transparent vector by itself, without any label or control background.
export async function exportMenuArrow(assets) {
  const svg='<svg xmlns="http://www.w3.org/2000/svg" width="14" height="14" viewBox="0 0 14 14">'+
    '<path d="M3 5L7 9L11 5" stroke="#fff" stroke-width="2" stroke-linecap="butt" stroke-linejoin="miter" fill="none"/></svg>';
  const browser=await chromium.launch({channel:'chrome',headless:true});
  try {
    const page=await browser.newPage({offline:true,deviceScaleFactor:1});
    const data=await page.evaluate(async svg=>{
      const c=document.createElement('canvas');
      c.width=c.height=14;
      const img=new Image();
      img.src='data:image/svg+xml;charset=utf-8,'+encodeURIComponent(svg);
      await img.decode();
      c.getContext('2d').drawImage(img,0,0);
      return c.toDataURL().split(',')[1];
    },svg);
    writeFileSync(new URL('menu-arrow.png',assets),Buffer.from(data,'base64'));
  } finally {await browser.close()}
}

// The miniature gradient and its glyph are rasterized together before
// compositing. Preserve the gradient's 8 x 8 device-pixel dither period.
async function labSymbol(assets,glyph){
  const svg='<svg xmlns="http://www.w3.org/2000/svg" width="20" height="20" viewBox="0 0 20 20">'+
    '<foreignObject width="20" height="20"><div xmlns="http://www.w3.org/1999/xhtml" '+
    'style="width:20px;height:20px;border-radius:5px;background:linear-gradient(145deg,#3b9bff,#14c4bd);'+
    'display:grid;place-items:center;">'+glyph+'</div></foreignObject></svg>';
  const browser=await chromium.launch({channel:'chrome',headless:true});
  try{
    const page=await browser.newPage({offline:true,deviceScaleFactor:1});
    const encoded=await page.evaluate(async svg=>{
      const img=new Image();
      img.src='data:image/svg+xml;charset=utf-8,'+encodeURIComponent(svg);
      await img.decode();
      const c=document.createElement('canvas');
      c.width=c.height=240;
      const ctx=c.getContext('2d');
      for(let y=0;y<8;y++)for(let x=0;x<8;x++)ctx.drawImage(img,8+x*25,8+y*25);
      return c.toDataURL().split(',')[1];
    },svg);
    const source=PNG.sync.read(Buffer.from(encoded,'base64'));
    const sheet=new PNG({width:160,height:160});
    for(let y=0;y<8;y++)for(let x=0;x<8;x++){
      PNG.bitblt(source,sheet,8+x*25,8+y*25,20,20,x*20,y*20);
    }
    writeFileSync(new URL('lab-mark.png',assets),PNG.sync.write(sheet));
  }finally{await browser.close()}
}
