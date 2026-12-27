import {chromium} from '@playwright/test';
import {mkdirSync, writeFileSync} from 'node:fs';
import {dirname,join,resolve} from 'node:path';
import {fileURLToPath} from 'node:url';
const dir=dirname(fileURLToPath(import.meta.url));
const raw=join(dir,'raw');
mkdirSync(raw,{recursive:true});
const browser=await chromium.launch({channel:'chrome',headless:true});
try {
  const page=await browser.newPage({offline:true,viewport:{width:768,height:900},deviceScaleFactor:1,reducedMotion:'reduce'});
  const cdp=await page.context().newCDPSession(page);
  await cdp.send('Emulation.setDefaultBackgroundColorOverride',{color:{r:0,g:0,b:0,a:0}});
  const browserInfo=await browser.newBrowserCDPSession();
  const {gpu}=await browserInfo.send('SystemInfo.getInfo');
  console.log(browser.version(),gpu.auxAttributes.glRenderer,gpu.featureStatus.rasterization);
  const meta={version:browser.version(),renderer:gpu.auxAttributes.glRenderer,raster:gpu.featureStatus.rasterization};
  const tiles=[];
  const add=(segments,opts={})=>tiles.push({segments,bg:36,ink:255,w:.875,...opts});
  const a=[9,3,3,9],b=[3,3,9,9],r=([x,y,X,Y])=>[X,Y,x,y];
  const combinations=[[a,b],[a],[b],[b,a],[r(a)],[r(b)],[r(a),r(b)]];
  for (const segments of combinations) for(const bg of [36,0,51,null,150]) add(segments,{bg});
  for (let i=0;i<256;i++) add([b],{bg:i});
  for (let i=0;i<256;i++) add([b],{ink:i});
  for (let i=1;i<=256;i++) add([b],{w:i/256});
  for (let i=0;i<256;i++) add([b],{dx:i/256});
  for (let i=1;i<=13;i++) for (const d of [1,-1]) for (const lift of [0,.25,.5,-.125]) {
    const seg=[1,6-i/2*d+lift,1+i,6+i/2*d+lift]; add([seg]); add([r(seg)]);
  }
  for (const segment of [[3,1,9,9],[2,4,9,9],[3,3,9,5],[2,2,9,7],[1,8,10,3],[3,6,9,6],[3,6.125,9,6.125],[3,6.5,9,6.5],[4,3,9,11]]) for(const d of [segment,r(segment)]) for(const bg of [36,51,0,77])for(const w of [.875,1,.5]) add([d],{bg,w});
  const cols=32,side=24;
  const html=tiles.map(({segments,bg,ink,w,dx=0},i)=>{
    const x=i%cols*side,y=Math.floor(i/cols)*side;
    const paths=segments.map(([x,y,X,Y])=>'<path d="M'+[x+dx,y,X+dx,Y].map(t=>t*2).join(' ')+'"/>').join('');
    const color=v=>v===null?'transparent':'rgb('+[v,v,v].join(',')+')';
    return '<div style="position:absolute;left:'+x+'px;top:'+y+'px;width:24px;height:24px;background:'+color(bg)+'"><svg style="position:absolute;left:6px;top:6px;overflow:visible" width="12" height="12" viewBox="0 0 24 24" fill="none" stroke="'+color(ink)+'" stroke-width="'+(2*w)+'" stroke-linecap="round" stroke-linejoin="round">'+paths+'</svg></div>';
  });
  const height=Math.ceil(tiles.length/cols)*side;
  await page.setViewportSize({width:cols*side,height:Math.max(900,height)});
  await page.setContent('<!DOCTYPE html><html><body style="margin:0">'+html.join('')+'</body></html>');
  const shot=await cdp.send('Page.captureScreenshot',{format:'png',optimizeForSpeed:true});
  const out=process.argv[2] || 'tiles';
  writeFileSync(join(raw,out+'.png'),Buffer.from(shot.data,'base64'),{flag:'wx'});
  writeFileSync(join(raw,out+'.json'),JSON.stringify({...meta,cols,side,tiles}),{flag:'wx'});
  console.log(tiles.length,height);
} finally {await browser.close()}
