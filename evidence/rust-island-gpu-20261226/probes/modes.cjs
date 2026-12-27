// Verify published renderers and summarize changes without subtracting the
// frames affected by the new gesture. Only disposal is excluded from pixels.
const fs = require('node:fs'), path=require('node:path'), crypto=require('node:crypto'), assert=require('node:assert/strict');
const tag=process.argv[2],root=path.resolve(__dirname,'..'),p=path.join(root,'parity');
assert.match(tag,/^gpui[0-9a-z-]+$/);
const read = f=>JSON.parse(fs.readFileSync(f));
const hash = name=>crypto.createHash('sha256').update(fs.readFileSync(name)).digest('hex');
const fingerprint=hash(path.join(root,'temp',tag+'.exe'));
function info(suffix,style){
 const agreement=read(path.join(root,'matched-'+tag+suffix+'.json'));
 assert.equal(agreement.status,'PASS');
 assert.equal(agreement.compared,2354);assert.equal(agreement.identical,2354);
 const run=agreement.gpu;
 const scope=read(path.join(p,run+'-scope.json'));
 assert.equal(scope.comparisonSha256,hash(path.join(p,run+'.json')));
 assert.equal(scope.required.frames,2279);assert.equal(scope.accepted.frames,75);
 const motion=read(path.join(p,run+'-motion.json'));
 assert.equal(motion.fields.length,16);assert.equal(motion.frames,2354);
 const report=read(path.join(p,run+'.json'));
 assert.equal(report.sha256,fingerprint);
 const cpu=read(path.join(p,agreement.cpu+'.json'));
 assert.equal(cpu.sha256,fingerprint);
 assert.deepEqual(cpu.summary,report.summary);
 const fieldCounts={};
 for(let t of motion.tracks){
   for(let r of t.mismatches){
      for(let k of Object.keys(r.diff))fieldCounts[k]=(fieldCounts[k]||0)+1;
   }
 }
 let tracks=[];
 for(let t of agreement.tracks) {
   assert.equal(t.c.effects,style);assert.equal(t.g.effects,style);
   assert.equal(t.c.shadows,false);assert.equal(t.g.shadows,false);
   assert.equal(t.cpuSHA,t.gpuSHA);
   assert.equal(t.changed,0);
   const data=name=>read(path.join(p,'temp',run,t.name,name+'.json'));
   const rows=data('pixels'),frames=data('geometry');
   let st={name:t.name,frames:0,exact:0,changed:0,visible:0,settled:0,settledExact:0,settledResiduals:[]};
   for(const [i,r] of rows.entries()){
     assert.equal(r.id,frames[i].id);
     if(['reduced','lab'].includes(t.name)&&r.id.slice(5)==='burn')continue;
     st.frames++;
     st.changed+=r.changed;st.visible+=r.visible;
     if(!r.changed)st.exact++;
     const f=frames[i].frame;
     if(f.settled&&f.interactive&&!f.active){
        st.settled++;
        if(!r.changed)st.settledExact++;
        else st.settledResiduals.push({id:r.id,changed:r.changed,max:r.maxDelta});
     }
   }
   tracks.push(st);
 }
 const sum=k=>tracks.reduce((n,t)=>n+t[k],0);
 for(const k of ['frames','exact','changed','visible'])assert.equal(sum(k),scope.required[k]);
 return {run,cpu:agreement.cpu,style,matched:agreement.identical,scope:scope.status,
    required:scope.required,differentFraction:scope.required.changed/scope.required.visible,
    accepted:scope.accepted,motion:{mismatched:motion.mismatched,fields:fieldCounts},sizeMismatches:scope.raw.sizeMismatches,
    shellSettled:sum('settled'),shellSettledExact:sum('settledExact'),tracks};
}
const classic=info('','classic'),standard=info('-standard','standard');
assert.equal(classic.motion.mismatched,0);
const edits={};
for(const t of classic.tracks){
 const folder=run=>path.join(p,'temp',run,t.name);
 const rows=read(path.join(folder(classic.run),'pixels.json'));
 const frames=read(path.join(folder(standard.run),'pixels.json'));
 for(const [i,r] of rows.entries()){
   assert.equal(frames[i].id,r.id);
   const file=r.id+'.png';
   if(hash(path.join(folder(classic.run),file))!==hash(path.join(folder(standard.run),file))){
     const key=t.name+'/'+r.id.slice(5);
     const group=edits[key]??={frames:0,first:r.id,classic:0,standard:0};
     group.frames++;group.last=r.id;
     group.classic+=r.changed;group.standard+=frames[i].changed;
   }
 }
}
const result={tag,qaExecutableSHA256:fingerprint,referenceSHA256:hash(path.join(p,'capture.json')),classic,standard,
   abridgement:'Only 75 disposal frames omitted from required. No gesture adjustment. The settled marker concerns the shell only. Child reveals, clocks and text may still advance.',
   differingStyleSteps:edits};
fs.writeFileSync(path.join(root,tag+'-modes.json'),JSON.stringify(result,null,2)+'\n',{flag:'wx'});
console.log(JSON.stringify([classic.required,standard.required,classic.motion,standard.motion,edits]));
