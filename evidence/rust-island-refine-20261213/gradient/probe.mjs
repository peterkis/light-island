// Isolated paint primitives only. No UI, application data or reference image inputs.
// Run node evidence/rust-island-refine-20261213/gradient/probe.mjs <new-output-dir>.
import {resolve,join} from 'node:path';
import {mkdirSync,writeFileSync} from 'node:fs';
import {createRequire} from 'node:module';
import {createHash} from 'node:crypto';
import {chromium} from '@playwright/test';
import assert from 'node:assert/strict';
const {PNG}=createRequire(import.meta.url)('playwright-core/lib/utilsBundle');
const out=resolve(process.argv[2]);mkdirSync(resolve(out,'..'),{recursive:true});mkdirSync(out);
const clamp=n=>Math.min(1,Math.max(0,n));
const quantize=n=>{const v=Math.fround(n/255);
 if(v<=0)return 0;
 const grid=2**(14-Math.floor(Math.log2(v)));
 return Math.round(Math.fround(Math.floor(v*grid)/grid*255));
};
function dither(x,y){let v=0;for(let b=0;b<3;b++)v=(v<<2)|(((y>>b)&1)<<1)|((x>>b)&1);return Math.round((v+.5)*255/64)/255-.5}
const rows=[];
const standard=['3b9bff','14c4bd',145];
const tests=[...[[44,10],[20,5],[55,12.5],[30,7.5]].map(p=>[...p,...standard]),
 [52,8,'fa6634','77aa98',37],[48,16,'4871ec','d46608',130],
 [36,6,'e17e7c','398877',215],[40,12,'151634','b7b65c',76]];
const browser=await chromium.launch({channel:'chrome',headless:true});
try{
 const page=await browser.newPage({offline:true,deviceScaleFactor:1,viewport:{width:768,height:256}});
 for(let [size,r,from,to,angle]of tests) {
 const coords=[];
 for(let i=0;i<24;i++)coords.push([8+(i%8)*80+((i+2)%8),8+Math.floor(i/8)*72+((Math.floor(i/8)+6)%8)]);
 const divs=coords.map(([x,y])=>'<div style="left:'+x+'px;top:'+y+'px"></div>').join('');
 await page.setContent('<style>body{margin:0;background:black}div{position:absolute;width:'+size+'px;height:'+size+'px;border-radius:'+r+'px;background:linear-gradient('+angle+'deg,#'+from+',#'+to+')}</style>'+divs);
 const file='tiles-'+rows.length+'.png';
 const bytes=await page.screenshot({path:join(out,file)});
 const {width,data}=PNG.sync.read(bytes);
 const a=Buffer.from(from,'hex'),b=Buffer.from(to,'hex');
 const sx=Math.sin(angle*Math.PI/180),dy=-Math.cos(angle*Math.PI/180),dist=size*(Math.abs(sx)+Math.abs(dy));
 const counts={size,r,from,to,angle,file,sha256:createHash('sha256').update(bytes).digest('hex'),pixels:0,oldChanged:0,changed:0,peak:0,origins:coords.length};
 for(let [ox,oy]of coords)for(let y=0;y<size;y++)for(let x=0;x<size;x++){
   counts.pixels++;const px=x+.5,py=y+.5;
   const cover=clamp(r+.5-Math.hypot(Math.max(0,r-px,px-size+r),Math.max(0,r-py,py-size+r)));
   const t=.5+((px-size/2)*sx+(py-size/2)*dy)/dist;
   const off=dither(ox+x,oy+y);
   let changed=false,old=false;
   for(let k=0;k<3;k++){
    const val=data[((y+oy)*width+ox+x)*4+k];const ink=t=>a[k]+(b[k]-a[k])*clamp(t);
    const was=Math.round(cover*255*clamp((ink(t)*65535/65536+off)/255));
    const now=quantize(cover*255*clamp((ink(t+1e-5)+off)/255));
    old||=was!==val;changed||=now!==val;counts.peak=Math.max(counts.peak,Math.abs(now-val));
   }
   counts.oldChanged+=+old;counts.changed+=+changed;
 }
 rows.push(counts);console.log(size,angle,counts.pixels,counts.oldChanged,counts.changed,counts.peak);
 }
 assert.ok(rows.every(r=>r.changed<r.oldChanged));
 const summary={browser:browser.version(),scope:'Isolated CSS gradient on opaque black, first 256 physical rows, DPR 1, all component bytes checked. No icon, blur or application scene.',rows};
 writeFileSync(join(out,'summary.json'),JSON.stringify(summary,null,2)+'\n',{flag:'wx'});
}finally{await browser.close()}
