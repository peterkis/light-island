import {chromium} from '@playwright/test';
import {writeFileSync} from 'node:fs';
const browser=await chromium.launch({channel:'chrome',headless:true});
try {
  const page=await browser.newPage({offline:true,viewport:{width:768,height:900},deviceScaleFactor:1,reducedMotion:'reduce'});
  const cdp=await page.context().newCDPSession(page);
  await cdp.send('Emulation.setDefaultBackgroundColorOverride',{color:{r:0,g:0,b:0,a:0}});
  const cases=JSON.parse(process.argv[2]);
  for (const opts of cases) {
    const {name,bg=36,ink=255,w=1.75,flow=0,len=6,dx=0,dy=0,mode=0,grid=16,pad=[4,6]}=opts;
    const html=[];
    const col=v=>v===null?'transparent':'rgb('+[v,v,v].join(',')+')';
    let a=[6+len/2+dx,6-len/2+dy,6-len/2+dx,6+len/2+dy],b=[6-len/2+dx,6-len/2+dy,6+len/2+dx,6+len/2+dy],r=([x,y,u,v])=>[u,v,x,y];
    const segments=opts.segments || [[a,b],[a],[b],[b,a],[r(a)],[r(b)],[r(a),r(b)]][flow];
    const paths=segments.map(ps=>'<path d="M'+ps.map(t=>t*2).join(' ')+'"/>').join('');
    const coords=[];
    for (let y=pad[1]; y<=888; y+=grid)for(let x=pad[0];x<=756;x+=grid) {
      const style=['','will-change:transform;','isolation:isolate; transform:translateZ(0);'][mode];
      html.push('<svg style="position:absolute;left:'+x+'px;top:'+y+'px;overflow:visible;'+style+'" width="12" height="12" viewBox="0 0 24 24" fill="none" stroke="'+col(ink)+'" stroke-width="'+w+'" stroke-linecap="round" stroke-linejoin="round">'+paths+'</svg>');
      coords.push([x,y]);
    }
    await page.setContent('<!DOCTYPE html><html><body style="margin:0;background:'+col(bg)+'">'+html.join('')+'</body></html>');
    const shot=await cdp.send('Page.captureScreenshot',{format:'png',optimizeForSpeed:true});
    writeFileSync('raw/'+name+'.png',Buffer.from(shot.data,'base64'),{flag:'wx'});
    writeFileSync('raw/'+name+'.json',JSON.stringify({bg,ink,w,segments,opts,coords}),{flag:'wx'});
    console.log(name,coords.length);
  }
} finally {await browser.close()}
