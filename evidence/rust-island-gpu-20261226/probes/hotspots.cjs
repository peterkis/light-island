// Locate remaining discrepancies after rendering. No test output enters the app.
const {PNG}=require('playwright-core/lib/utilsBundle'),fs=require('node:fs'),path=require('node:path');
const base=path.resolve(__dirname,'../parity/temp'),tag=process.argv[2];
const phases=process.argv.slice(3);
function read(...segments){return fs.readFileSync(path.join(base,...segments));}
for(const arg of phases){
 const [name,...ranges]=arg.split(':');
 const data=JSON.parse(read(tag,name,'geometry.json')),stats=JSON.parse(read(tag,name,'pixels.json'));
 let ranged=new Set();
 for(let range of ranges){
  const [a,b=a]=range.split('-').map(Number);
  for(let i=a;i<=b;i++)ranged.add(i);
 }
 const results=[];
 for(let i of ranged){
  const entry=data[i],id=entry.id,s=entry.frame,f=id+'.png';
  const a=PNG.sync.read(read(name,'reference',f)),b=PNG.sync.read(read(tag,name,f));
  if(stats[i].id!==id)throw Error('Identity');
  let largest=null;
  const samples=[];
  const map={};
  let count=0,error=0,solid=0,above=0;
  for(let j=0;j<a.data.length;j+=4) {
    const r=a.data[j]-b.data[j],g=a.data[j+1]-b.data[j+1],blue=a.data[j+2]-b.data[j+2],alpha=a.data[j+3]-b.data[j+3];
    if(!(r||g||blue||alpha))continue;
    const peak=Math.max(Math.abs(r),Math.abs(g),Math.abs(blue),Math.abs(alpha));
    const e=Math.abs(r)+Math.abs(g)+Math.abs(blue)+Math.abs(alpha);
    const x=(j>>2)%a.width,y=Math.floor((j>>2)/a.width);
    const cell=[x>>5,y>>4].join(',');
    count++;error+=e;
    if(a.data[j+3]===255&&b.data[j+3]===255)solid++;
    if(peak>32)above++;
    if(!largest||largest.delta<peak)largest={x,y,a:[...a.data.slice(j,j+4)],b:[...b.data.slice(j,j+4)],delta:peak};
    const q=map[cell]??={cnt:0,e:0,x:999,y:999,xx:0,yy:0,peak:0,pos:0,neg:0};
    q.cnt++;q.e+=e;q.x=Math.min(q.x,x);q.y=Math.min(q.y,y);q.xx=Math.max(q.xx,x);q.yy=Math.max(q.yy,y);q.peak=Math.max(q.peak,peak);
    if(r+g+blue>=0)q.pos+=r+g+blue;else q.neg-=r+g+blue;
  }
  if(count!==stats[i].changed||error!==stats[i].absoluteError)throw Error('Difference count changed');
  const hotspots=Object.values(map).sort((x,y)=>y.e-x.e).slice(0,5).map(q=>[q.x,q.xx,q.y,q.yy].join('/')+'='+q.e+'('+q.cnt+',+'+q.pos+',-'+q.neg+')');
  const t=s.content;
  results.push({i,id,count,error,above,solid,largest,hotspots,content:t,stagger:s.stagger_ms});
  if(!process.env.DETAILS)console.log(name,id,'diff',count,'err',error,'>32',above, 'blur',+t.blur.toFixed(4),largest&&[largest.x,largest.y,largest.a.join('.'),largest.b.join('.')].join(':'),hotspots.slice(0,3).join(' '));
 }
 if(process.env.DETAILS)console.log(JSON.stringify(results));
}
