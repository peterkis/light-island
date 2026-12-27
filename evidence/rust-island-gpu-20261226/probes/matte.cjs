// Additional analysis of a strict PNG comparison. This does not affect
// the RGBA verdict, and is not a screenshot taken after DWM composition.
const fs=require('node:fs'),os=require('node:os'),assert=require('node:assert/strict');
const path=require('node:path'),crypto=require('node:crypto');
const {PNG}=require('playwright-core/lib/utilsBundle');
const tag=process.argv[2],root=path.resolve(__dirname,'..');
assert.match(tag,/^gpui\d+$/);
os.setPriority(0,os.constants.priority.PRIORITY_BELOW_NORMAL);
const load=f=>JSON.parse(fs.readFileSync(f));
const sha=b=>crypto.createHash('sha256').update(b).digest('hex');
const profiles=load(path.join(root,tag+'-modes.json'));
const base=path.join(root,'parity'),raw=path.join(base,'temp');
const colors={light:[219,229,232],dark:[0,16,9]};
const fresh=()=>({frames:0,exact:0,total:0,worst:0,sum:0,sumSquares:0,above8:0,above32:0,above64:0,hist:new Array(256).fill(0)});
const report={tag,method:'Per-channel rounded straight RGBA source-over on two uniform sRGB plates. Every strictly different pixel retained. Shadow omitted. Not a desktop capture.',colors};
const compose=(channel,alpha,matte)=>Math.floor((alpha*channel+(255-alpha)*matte+127)/255);
const add=(bucket,delta)=>{
 bucket.total+=Number(delta>0);
 bucket.sum+=delta;
 bucket.sumSquares+=delta*delta;
 bucket.worst=Math.max(bucket.worst,delta);
 bucket.above8+=Number(delta>8);bucket.above32+=Number(delta>32);bucket.above64+=Number(delta>64);
 bucket.hist[delta]++;
};
let same=new Map();
for(const mode of ['classic','standard']){
 const t=profiles[mode],run=load(path.join(base,t.run+'.json'));
 const dst=report[mode]={run:t.run,strict:fresh(),light:fresh(),dark:fresh(),largest:[],tracked:[]};
 for(const {name,sha256} of run.tracks) {
    const refs=load(path.join(raw,name,'browser.json'));
    const data=load(path.join(raw,t.run,name,'pixels.json'));
    const agg=crypto.createHash('sha256');
    const local={name,changed:0,dark:0,light:0,frames:0};
    for(const [i,row] of data.entries()){
       const id=row.id;
       assert.equal(id,refs[i].id);
       const bytes=fs.readFileSync(path.join(raw,t.run,name,id+'.png'));
       const h=sha(bytes);
       agg.update(h);
       if(['lab','reduced'].includes(name)&&id.slice(5)==='burn')continue;
       const key=name+'/'+id+'/'+h;
       let samples=same.get(key);
       if(!samples){
         samples=[];
         if(row.changed){
           const src=fs.readFileSync(path.join(raw,name,'reference',id+'.png'));
           assert.equal(sha(src),refs[i].sha256);
           const a=PNG.sync.read(src),b=PNG.sync.read(bytes);
           assert.equal(a.width,b.width);assert.equal(a.height,b.height);
           const [x0,y0,x1,y1]=row.bounds;
           for(let y=y0;y<=y1;y++)for(let x=x0;x<=x1;x++){
             const j=(y*a.width+x)*4;
             if(a.data.readUInt32LE(j)===b.data.readUInt32LE(j))continue;
             const u=a.data[j+3],v=b.data[j+3];
             let high=Math.abs(u-v),light=0,dark=0;
             for(let k=0;k<3;k++){
               const p=a.data[j+k],q=b.data[j+k];
               high=Math.max(high,Math.abs(p-q));
               light=Math.max(light,Math.abs(compose(p,u,colors.light[k])-compose(q,v,colors.light[k])));
               dark=Math.max(dark,Math.abs(compose(p,u,colors.dark[k])-compose(q,v,colors.dark[k])));
             }
             samples.push(high,light,dark);
           }
         }
         if(mode==='classic')same.set(key,Uint8Array.from(samples));
       }
       assert.equal(samples.length,row.changed*3);
       let dark=0,light=0,worst=0;
       for(let k=0;k<samples.length;k+=3){
          add(dst.strict,samples[k]);add(dst.light,samples[k+1]);add(dst.dark,samples[k+2]);
          light+=Number(samples[k+1]>0);dark+=Number(samples[k+2]>0);
          worst=Math.max(worst,samples[k+1],samples[k+2]);
       }
       local.changed+=row.changed;local.light+=light;local.dark+=dark;local.frames++;
       dst.strict.frames++;dst.light.frames++;dst.dark.frames++;
       dst.strict.exact+=Number(!row.changed);dst.light.exact+=Number(!light);dst.dark.exact+=Number(!dark);
       if(worst)dst.largest.push({name,id,light,dark,worst});
    }
    assert.equal(agg.digest('hex'),sha256);
    dst.tracked.push(local);
 }
 dst.largest.sort((a,b)=>b.worst-a.worst);dst.largest.length=Math.min(20,dst.largest.length);
 assert.equal(dst.strict.frames,t.required.frames);assert.equal(dst.strict.exact,t.required.exact);
 assert.equal(dst.strict.total,t.required.changed);
 for(const k of ['strict','light','dark']) {
  const m=dst[k];m.meanMaximumDelta=m.sum/t.required.visible;
  console.log(mode,k,m.exact,m.total,m.worst,m.above32,m.above64,m.meanMaximumDelta.toFixed(5));
 }
}
fs.writeFileSync(path.join(root,tag+'-matte.json'),JSON.stringify(report,null,2)+'\n',{flag:'wx'});
