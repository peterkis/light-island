// Locate ink movement without cropping a comparison or modifying its criteria.
const fs=require('node:fs'),path=require('node:path'),{PNG}=require('playwright-core/lib/utilsBundle');
const [tag,track,a,b,...args]=process.argv.slice(2);
const folder=path.resolve(__dirname,'../parity/temp'),layout=JSON.parse(fs.readFileSync(path.join(folder,'run-2026-12-26T02-31-25-898Z',track,'geometry.json')));
function group(image,bounds,limit){
  let [x0,y0,x1,y1]=bounds;
  let w=0,x=0,y=0;
  for(let i=y0;i<y1;i++)for(let j=x0;j<x1;j++){
   let k=4*(image.width*i+j);
   let ink=Math.max(0, image.data[k]-limit);
   x+=(j+.5)*ink;y+=(i+.5)*ink;w+=ink;
  }
  return [x/w,y/w,w];
}
function diff(n){return +n.toFixed(3)}
for(let i=+a;i<+b;i++){
  let {frame:f,id}=layout[i];
  let orig=PNG.sync.read(fs.readFileSync(path.join(folder,track,'reference',id+'.png')));
  let dest=tag.startsWith('run-')?path.join(folder,tag):path.resolve(__dirname,'../temp/measure',tag);
  let test=PNG.sync.read(fs.readFileSync(path.join(dest,track,id+'.png')));
  let out=[i,...Object.values(f.content).map(diff),diff(f.content_ms)];
  for(let arg of args){
   let bounds=arg.split(',').map(Number),n=bounds[4]||0;
   let left=group(orig,bounds,n),right=group(test,bounds,n);
   out.push('|',diff(left[0]),diff(left[1]),diff(right[0]-left[0]),diff(right[1]-left[1]),diff(right[2]-left[2]));
  }
  console.log(out.join(' '));
}
