const fs=require('node:fs'),path=require('node:path'),crypto=require('node:crypto'),assert=require('node:assert/strict');
const [cpu,gpu,tag]=process.argv.slice(2);
const task=path.resolve(__dirname,'..'),{PNG}=require("playwright-core/lib/utilsBundle");
const read=file=>JSON.parse(fs.readFileSync(file));
const sha=b=>crypto.createHash('sha256').update(b).digest('hex');
const base=path.join(task,'parity','temp');
function fixture(id){
 const folder=id.startsWith("run-")?path.join(base,id):path.join(task,"temp",id);
 assert.ok(fs.existsSync(folder));return folder;
}
for(let key of [cpu,gpu,tag])assert.match(key,/^[a-zA-Z0-9-]+$/);
const report={cpu,gpu,status:"RED",compared:0,identical:0,differingPixels:0,peak:0,absoluteError:0,tracks:[],filters:0,gpui:0};
const fixtures=read(path.join(task,'parity','capture.json'));
for(let t of fixtures.tracks){
 let a=path.join(fixture(cpu),t.name),b=path.join(fixture(gpu),t.name);
 const c=read(path.join(a,'renderer.json')),g=read(path.join(b,'renderer.json'));
 assert.equal(c.renderer,"cpu");assert.equal(g.renderer,"gpu");assert.equal(g.engine,"gpui_renderer_d3d11");assert.ok(g.gpuiFrames>0);
 assert.equal(c.effects,g.effects);assert.ok(g.adapter);
 const ag=read(path.join(a,"geometry.json")),bg=read(path.join(b,"geometry.json"));
 assert.equal(ag.length,t.frames);assert.equal(ag.length,bg.length);
 assert.equal(c.frames,ag.length);assert.equal(g.frames,ag.length);assert.deepEqual(ag,bg);
 let pa=0,changed=0,abs=0,peak=0,byFrame=[];
 const h1=crypto.createHash('sha256'),h2=crypto.createHash('sha256');
 for(let {id}of ag){
  let u=fs.readFileSync(path.join(a,id+'.png')),v=fs.readFileSync(path.join(b,id+'.png'));
  h1.update(sha(u));h2.update(sha(v));
  if(u.equals(v)){pa++;continue}
  const p=PNG.sync.read(u),q=PNG.sync.read(v); assert.equal(p.width,q.width);assert.equal(p.height,q.height);
  let n=0,e=0,m=0,examples=[];
  for(let i=0;i<p.data.length;i+=4){
   if(p.data.readUInt32LE(i)===q.data.readUInt32LE(i))continue;
   n++;
   if(examples.length<3)examples.push([i/4%p.width,Math.floor(i/4/p.width),p.data.toString('hex',i,i+4),q.data.toString('hex',i,i+4)]);
   for(let x=0;x<4;x++){let d=Math.abs(p.data[i+x]-q.data[i+x]);m=Math.max(m,d);e+=d;}
  }
  byFrame.push({id,n,e,m,examples});changed+=n;abs+=e;peak=Math.max(m,peak);
 }
 report.compared+=ag.length;report.identical+=pa; report.differingPixels+=changed; report.peak=Math.max(peak,report.peak);report.absoluteError+=abs;report.filters+=g.filters;report.gpui+=g.gpuiFrames;
 report.tracks.push({name:t.name,c,g,geometryEqual:true,cpuSHA:h1.digest('hex'),gpuSHA:h2.digest('hex'),identical:pa,changed,abs,peak,byFrame});
 console.log(t.name,g.frames,g.gpuiFrames,g.filters,'exact',pa,'diff',changed,abs,'worst',peak,byFrame.slice(0,1));
}
assert.equal(report.compared,2354);assert.ok(report.filters>0);
if(report.identical===report.compared)report.status='PASS';
fs.writeFileSync(path.join(task,tag+'.json'),JSON.stringify(report,null,2)+'\n',{flag:'wx'});
console.log(report.status,report.identical,report.differingPixels,report.absoluteError,'GPUI',report.gpui,'Filters',report.filters);
if(report.status!=='PASS')process.exitCode=1;
