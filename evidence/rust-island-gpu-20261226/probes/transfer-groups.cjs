// Compare alternative transfer rules per physical rendering situation.
const fs=require('node:fs'),path=require('node:path'),base=path.resolve(__dirname,'..');
const tag=process.argv[2],list=process.argv.slice(3),log=read('temp/measure/'+list[0]+'/log.json');
function read(p){return JSON.parse(fs.readFileSync(path.join(base,p)))}
let groups={};
for(const entry of log.tracks){
 const track=entry.split(':')[0];
 const g=read('parity/temp/'+tag+'/'+track+'/geometry.json');
 const p=read('parity/temp/'+tag+'/'+track+'/pixels.json');
 let data=list.map(k=>read('temp/measure/'+k+'/'+track+'/geometry.json'));
 for(let i=0;i<data[0].length;i++){
   let id=data[0][i].id,n=+id.slice(0,4),f=g[n].frame;
   const results=data.map(a=>a[i]);
   if(p[n].id!==id||results.some(v=>v.id!==id))throw Error('frame identity');
   const {opacity,scale,blur}=f.content;
   if(opacity<=0||opacity>=1||id.endsWith('-burn'))continue;
   const sigma=scale*blur;
   const hint=sigma>4?'large':sigma>2/3?'two':sigma>=0.25?'compact':'none';
   let key=[f.surface,f.stagger_ms==null?'exit':'enter',hint].join('/');
   if(process.env.GROUP==='track')key=[track,id.slice(5),key].join('/');
   if(process.env.GROUP==='frame')key=[track,id,key].join('/');
   if(!groups[key])groups[key]={n:0,base:0,test:list.map(()=>[0,0,0,0,0])};
   const dest=groups[key];
   dest.n++;
   dest.base+=p[n].changed;
   for(let j=0;j<list.length;j++){
      const stats=dest.test[j],a=results[j];
      stats[0]+=a.changed;stats[1]+=a.error;
      stats[2]+=Number(a.changed>results[0].changed);
      stats[3]+=Number(a.changed<results[0].changed);
      stats[4]+=Number(a.changed>0&&p[n].changed===0);
   }
 }
}
console.log('group N base',list.join(' '),'pixels:error:+worse:-better:lost');
for(const [name,u] of Object.entries(groups))console.log(name,u.n,u.base,u.test.map((a,i)=>i===0?a.slice(0,2).join('/'):a.slice(0,4).map((x,j)=>j<2?x-u.test[0][j]:x).join('/')+(a[4]?' loss'+a[4]:'')).join(' '))
