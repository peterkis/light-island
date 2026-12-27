// Inspect *unaltered* final pixels from the GPUI readback against a gray backdrop.
const {PNG} = require('playwright-core/lib/utilsBundle');
const fs=require('node:fs'),path=require('node:path');
const [tag,...samples]=process.argv.slice(2);
const root=path.resolve(__dirname,'../temp/tether',tag);
const geometry=JSON.parse(fs.readFileSync(path.join(root,'live/geometry.json')));
const options=samples.length?samples.map(Number):[0,15,21,28,39,49,60,68,72,75,78,89,110,134,146,169,187,199,202,205,214,236];
const views=options.map(i=> {
 const pose=geometry[i];
 const img=PNG.sync.read(fs.readFileSync(path.join(root,'live',pose.id+'.png')));
 let left=img.width, right=0, height=0;
 for(let y=0;y<img.height;y++) for(let x=0;x<img.width;x++) {
   const at=(y*img.width+x)*4;
   const a=img.data[at+3]/255;
   if(a){left=Math.min(left,x);right=Math.max(right,x+1);height=Math.max(height,y+1);}
   for(let j=0;j<3;j++)img.data[at+j]=Math.round([187,211,233][j]*(1-a)+a*img.data[at+j]);
   img.data[at+3]=255;
 }
 console.log(i,pose.unit,pose.contours.length,left,right,height);
 return {img,left,right,height};
});
let width=0,height=0;
for(let k=0;k<views.length;k+=2) {
 const row=views.slice(k,k+2);
 width=Math.max(width,...row.map(v=>v.right-v.left+8));
 const h=Math.max(...row.map(v=>v.height))+4;
 for(const v of row)Object.assign(v,{y:height,h});
 height+=h;
}
const page=new PNG({width:2*width,height});
for(const [i,v] of views.entries()) {
 const n=v.right-v.left;
 const x=(i%2)*width+Math.floor((width-n)/2);
 PNG.bitblt(v.img,page,v.left,0,n,v.h-3,x,v.y);
}
fs.writeFileSync(path.join(root,'live-sheet.png'),PNG.sync.write(page));
