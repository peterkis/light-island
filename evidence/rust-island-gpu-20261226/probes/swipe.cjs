const {PNG}=require('playwright-core/lib/utilsBundle'),fs=require('node:fs');
const base=__dirname+'/../parity/temp/',tag=process.argv[2];
const g=JSON.parse(fs.readFileSync(base+tag+'/swipe/geometry.json'));
for(let i=14;i<=57;i++){
 let {id,frame:f}=g[i], x=f.shape.shift;
 let [a,b]=[base+'swipe/reference/',base+tag+'/swipe/'].map(p=>PNG.sync.read(fs.readFileSync(p+id+'.png')));
 let hits=Array.from({length:6},()=>[0,0,0]);
 let left=Math.floor(218+x);
 for(let y=0;y<90;y++)for(let u=0;u<768;u++){
   let j=4*(y*768+u);
   let e=0,max=0;
   for(let z=j;z<j+4;z++){let d=Math.abs(a.data[z]-b.data[z]);max=Math.max(max,d);e+=d}
   if(!e)continue;
   let n=u-left;
   let kind=a.data[j+3]!==b.data[j+3]?5:n<47&&y>=21&&y<68?(n>8&&n<=35&&y>30&&y<=57?1:0):n<270?2:n<300?3:4;
   hits[kind][0]++;hits[kind][1]+=e;hits[kind][2]=Math.max(hits[kind][2],max);
 }
 const vals=p=>[0,1,43,44].map(j=>p.data[4*(44*768+left+j)]).join('.');
 if(i<25||i%5===0||i>53)console.log(i,x.toFixed(5),vals(a),vals(b),...hits.map(([n,e,k])=>[n,e,k].join('/')));
}
