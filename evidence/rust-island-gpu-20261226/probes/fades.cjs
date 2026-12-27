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
function report(first,last){
 const inputs=[],g=[];
 for(let i=first;i<=last;i++)inputs.push([load(i),load(i,false),poses[i].frame.content.opacity]);
 const [raw,test]=inputs.at(-1);
 let discrepancies=0;
 for(let i=0;i<raw.data.length;i+=4){
   if(!inputs.some(([a,b])=>a.data.readUInt32LE(i)!=b.data.readUInt32LE(i)))continue;
   discrepancies++;
   const x=(i/4)%raw.width,y=Math.floor(i/4/raw.width);
   if(discrepancies<9)for(let k=0;k<3;k++) {
     const rows=inputs.map(([a,b,o])=>[a.data[i+k],b.data[i+k],Math.round(o*255)]);
     if(rows.every(([a,b])=>a===b))continue;
     let fit=[];for(let p=0;p<256;p++)if(rows.slice(0,-1).every(([a,b,o])=>quantize(p*o/255)===a))fit.push(p);
     console.log(x,y,k,'rest',raw.data[i+k],test.data[i+k], 'ink',fit,'reference',rows.map(v=>v[0]).join(' '),'ours',rows.map(v=>v[1]).join(' '));
   }
 }
 console.log(first,'different',discrepancies);
}
report(3,12);report(48,57);
