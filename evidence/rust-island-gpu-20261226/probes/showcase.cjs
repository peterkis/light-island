// Build an offline, synchronized comparison. Only crop transparent padding.
const fs=require('fs'),assert=require('node:assert/strict'),path=require('path'),crypto=require('crypto');
const {PNG}=require('playwright-core/lib/utilsBundle');
const task=path.resolve(__dirname,'..'),source=path.join(task,'parity/temp'),root=path.resolve(task,'../..');
const tag=process.argv[2],published=JSON.parse(fs.readFileSync(path.join(task,'matched-'+tag+'-standard.json')));
assert.match(tag,/^[a-zA-Z0-9-]+$/);
const report=JSON.parse(fs.readFileSync(path.join(task,'matched-'+tag+'.json')));
assert.equal(report.status,'PASS'); assert.equal(published.status,'PASS');
const original=(track,file)=>path.join(source,track,'reference',file);
const hardware=(track,file)=>path.join(source,report.gpu,track,file);
const extra=(track,file)=>path.join(source,published.gpu,track,file);
const scenes=[
 ['activity',194,264,'副岛归位','原组件自动分出圆形入口。新默认交互把次要活动收进同一个轮廓，按住它才会分离。',416,62],
 ['activity',0,59,'通知展开','形状弹簧与内容淡入同时推进。逐帧查看文字、按钮和轮廓的相对位置。',472,126],
 ['timer',0,60,'计时器','文字和图标保持原有展开时序，GPUI 在同一张图形表面合成滤镜。',462,224],
 ['timer',60,97,'按钮按压','观察手势按下再释放时，图标与背景各自的运动。',462,217],
 ['dock',37,124,'切换停靠','放大文字时，边角与内容随不同的时间曲线重排。',648,382],
];
const bank=[],index=new Map(),nonempty=buf=>buf.compare(empty,0,buf.length)!==0,empty=Buffer.alloc(768*4);
const hash=b=>crypto.createHash('sha256').update(b).digest('hex');
function picture(full,w,h){
 const b=fs.readFileSync(full),key=w+'/'+h+'/'+hash(b);
 if(index.has(key))return index.get(key);
 const src=PNG.sync.read(b),out=new PNG({width:w,height:h});
 const left=Math.floor((src.width-w)/2);
 for(let y=0;y<src.height;y++){
   let view=src.data.subarray(y*src.width*4,(y+1)*src.width*4);

   if(y>=h?nonempty(view):nonempty(view.subarray(0,left*4))||nonempty(view.subarray((left+w)*4))){
     throw Error("Insufficient preview bounds "+full+' '+w+'/'+h+' row '+y);
   }
 }
 PNG.bitblt(src,out,left,0,w,h,0,0);
 const result=bank.push(PNG.sync.write(out).toString('base64'))-1;
 index.set(key,result);return result;
}
const chapters=scenes.map(([name,a,b,title,subtitle,w,h])=>{
 let folder=path.join(source,report.gpu,name);
 const poses=JSON.parse(fs.readFileSync(path.join(folder,'geometry.json')));
 const rows=JSON.parse(fs.readFileSync(path.join(folder,'pixels.json')));
 const ref=JSON.parse(fs.readFileSync(path.join(source,name,'browser.json')));
 const style=JSON.parse(fs.readFileSync(extra(name,'renderer.json')));
 assert.equal(style.engine,'gpui_renderer_d3d11');assert.equal(style.effects,'standard');
 const runtime=JSON.parse(fs.readFileSync(extra(name,'pixels.json')));
 const frames=[];
 for(let i=a;i<=b;i++){
   const frame=rows[i],file=frame.id+'.png';
   assert.equal(ref[i].id,frame.id);assert.equal(poses[i].id,frame.id);
   assert.equal(hash(fs.readFileSync(original(name,file))),ref[i].sha256);
   assert.equal(hash(fs.readFileSync(hardware(name,file))),hash(fs.readFileSync(path.join(source,report.cpu,name,file))));
   frames.push({id:frame.id,now:frame.now-rows[a].now,diff:frame.changed,live:runtime[i].changed,
      images:[original,hardware,extra].map(f=>picture(f(name,file),w,h))});
 }
 return {title,subtitle,w,h,frames};
});
for(const [suffix,title,subtitle] of [
 ['solo','单独计时','从正在倒计时的主岛拖走计时器，待机岛留在屏幕顶端。'],
 ['drag','液态拖放','按住计时器，拖出后松手停放。再次靠近，液桥连上时松手归并。']
]){
 const label=tag+'-'+suffix;
 const dir=path.join(task,'temp/tether',label);
 const proof=JSON.parse(fs.readFileSync(path.join(task,'tether',label+'.json')));
 assert.equal(proof.status,'PASS');assert.ok(proof.backends.gpu.shadows);assert.equal(proof.scale,1);
 const timeline=JSON.parse(fs.readFileSync(path.join(dir,'timeline.json')));
 const w=timeline.width,h=timeline.height;
 const verify=crypto.createHash('sha256');
 const frames=timeline.frames.map((p,i)=>{
  const file=path.join(dir,'gpu',p.id+'.png');
  verify.update(hash(fs.readFileSync(file)));
  return {id:p.id,now:p.now,images:[picture(file,w,h)]};
 });
 assert.equal(verify.digest('hex'),proof.hash);
 chapters.unshift({title,subtitle,w,h,frames,gesture:true});
}
const data={bank,chapters,tag},target=path.join(root,'dist','samewave-'+tag+'-effects.html');
const file=fs.readFileSync(path.join(__dirname,'showcase.html'),'utf8').replace('/*INPUT*/null',()=>JSON.stringify(data));
fs.writeFileSync(target,file,{flag:'wx'});
console.log('chapters',chapters.length,'frames',chapters.map(x=>x.frames.length),'unique',bank.length,'bytes',Buffer.byteLength(file),'sha256',hash(file));
