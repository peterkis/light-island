// Sum the error of repeated colors and scan lines without altering the exact comparison.
const fs=require('node:fs'),{PNG}=require('playwright-core/lib/utilsBundle'),path=require('node:path');
const [tag,...tracks]=process.argv.slice(2);
const base=path.resolve(__dirname,'../parity/temp');
for(let track of tracks){
 let [id,aa,bb,xx=0,yy=0,xx1=768,yy1=900]=track.split(':');
 let p=path.join(base,tag,id),items=JSON.parse(fs.readFileSync(path.join(p,'pixels.json')));
 let aa0=Number(aa),bb0=+(bb||aa);
 let same={},colors={},hmap={},vmap={},all=0,error=0,sign=[0,0],peak=0;
 for(let i=aa0;i<=bb0;i++){
   const f=items[i].id+'.png';
   let [a,b]=[path.join(base,id,'reference',f),path.join(p,f)].map(x=>PNG.sync.read(fs.readFileSync(x)));
   for(let y=+yy;y<+yy1;y++)for(let x=+xx;x<+xx1;x++){
    const j=(x+y*768)*4;
    let delta=0,e=0;
    for(let k=0;k<4;k++){let v=a.data[j+k]-b.data[j+k];delta+=v;e+=Math.abs(v)}
    if(!e)continue;
    const small=o=>o.data[j]===o.data[j+1]&&o.data[j]===o.data[j+2]&&o.data[j+3]===255?o.data[j]:[...o.data.subarray(j,j+4)].join(',');
    const key=small(a)+'/'+small(b);
    const horizontal=a.data[j+3]===255&&a.data[j]===a.data[j+4]&&a.data[j]===a.data[j-4];
    colors[key]=(colors[key]||0)+1;
    hmap[y]=(hmap[y]||0)+1;
    vmap[x]=(vmap[x]||0)+1;
    if(horizontal)same[key]=(same[key]||0)+1;
    all++;error+=e;peak=Math.max(peak,e);
    sign[delta>0?0:1]++;
   }
 }
 const sorted=(o,n)=>Object.entries(o).sort((a,b)=>b[1]-a[1]).slice(0,n).map(([x,y])=>x+'='+y).join(' ');
 console.log(track,all,error,sign.join('/'),'flat',Object.values(same).reduce((x,y)=>x+y,0),'peak',peak,'C',sorted(colors,5),'Y',sorted(hmap,5),'X',sorted(vmap,3));
}
