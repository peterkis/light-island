// Measure local versus parent texture coordinates of a translated icon.
const {PNG}=require('playwright-core/lib/utilsBundle'),fs=require('node:fs'),path=require('node:path');
const base=path.resolve(__dirname,'../parity/temp'),tag=process.argv[2],track=process.argv[3]||'reduced';
const poses=JSON.parse(fs.readFileSync(path.join(base,tag,track,'geometry.json')));
function load(i,ref=true){
 const f=poses[i].id+'.png';
 return PNG.sync.read(fs.readFileSync(path.join(base,...(ref?[track,'reference']:[tag,track]),f)));
}
function quantize(v) {
 const f=new Float32Array([v/255]),u=new Uint32Array(f.buffer);
 u[0]&=0xfffffe00;return Math.round(f[0]*255);
}
const a=PNG.sync.read(fs.readFileSync('native-island/assets/lab-mark.png'));
for(let i=48;i<=57;i++){
 let o=load(i),q=load(i,false),f=poses[i].frame;
 let table=Array.from({length:256},(_,v)=>quantize(v*Math.round(f.content.opacity*255)/255));
 let e=[];
 for(let p=0;p<64;p++){
  let err=0,n=0;
  for(let y=0;y<20;y++)for(let x=0;x<20;x++){
    let j=4*((y+16)*768+218+x),k=4*((y+Math.floor(p/8)*20)*a.width+p%8*20+x);
    for(let ch=0;ch<3;ch++){
      const value=table[Math.round(a.data[k+ch]*a.data[k+3]/255)];
      err+=Math.abs(value-o.data[j+ch]);
      n+=Math.abs(value-q.data[j+ch]);
    }
  }
  e.push([p,err,n]);
 }
 const order=j=>e.sort((a,b)=>a[j]-b[j]).slice(0,3);
 console.log(i,'src',JSON.stringify(order(1)),'actual',JSON.stringify(order(2)));
}
