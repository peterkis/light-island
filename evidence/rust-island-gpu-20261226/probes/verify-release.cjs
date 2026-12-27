const fs=require('node:fs'),assert=require('node:assert/strict'),path=require('node:path'),crypto=require('node:crypto');
const task=path.resolve(__dirname,'..'),root=path.resolve(task,'../..'),tag=process.argv[2];
assert.match(tag,/^gpui\d+$/);
const read=f=>JSON.parse(fs.readFileSync(path.join(task,f+'.json')));
const h=p=>crypto.createHash('sha256').update(fs.readFileSync(p)).digest('hex');
const delivery=read(tag+'-delivery'),modes=read(tag+'-modes'),tree=read(tag+'-tree');
assert.equal(delivery.tree,h(path.join(task,tag+'-tree.json')));
for(let [f,hash] of Object.entries(tree.sha256))assert.equal(hash,h(path.join(root,f)),f);
const dist=path.join(root,'dist');
assert.equal(delivery.exe,h(path.join(dist,'desktop/samewave-island.exe')));
assert.equal(delivery.exe,h(path.join(dist,'samewave-island-'+tag,'samewave-island.exe')));
assert.equal(delivery.exe,h(path.join(root,'native-island/target/release/samewave-island.exe')));
assert.equal(delivery.archive,h(path.join(root,delivery.output)));
assert.equal(modes.qaExecutableSHA256,h(path.join(task,'temp',tag+'.exe')));
const workbench=h(path.join(dist,'desktop/samewave-workbench.exe'));
const number=tag.slice(4);
const a=read('standalone-'+(tag==='gpui33'?'1':number)+'/results');
assert.equal(a.appSHA256,delivery.exe);
assert.equal(a.status,'PASS');assert.ok(a.qaDisabled&&a.activated);
for(let k of ['ownedListeners','browserModules','children','remainingApps'])assert.deepEqual(a[k],[]);
const evidence={tag,release:delivery.exe,qa:modes.qaExecutableSHA256,workbench,standalone:a.status,
 tests:[],timelines:[],desktopPairs:{}};
const pair=read('still'+number+'/pairs');
assert.equal(pair.status,'PASS');assert.equal(pair.comparisons.length,36);assert.equal(pair.trials.length,9);
assert.ok(pair.comparisons.every(t=>t.all.changed===0)&&pair.trials.every(t=>t.repeat.all.changed===0));
evidence.desktopPairs={rest:pair.trials.length,pairs:pair.comparisons.length,changed:0};
for(let label of process.argv.slice(3)){
 let r=read(label+'/results');
 assert.equal(r.status,'PASS',label);assert.deepEqual(r.remainingApps,[]);assert.deepEqual(r.remainingListeners,[]);
 const island=r.launches.filter(p=>path.basename(p.executable)=='samewave-island.exe');
 assert.ok(island.length>0);
 for(let p of r.launches){
  assert.equal(p.sha256,island.includes(p)?delivery.exe:workbench,label);
  assert.equal(p.exitCode===0||p.shutdown==='forced crash test',true,label);
  if(island.includes(p)){
   assert.deepEqual(p.children,[]);
   assert.ok(!p.survivingChildren?.length);
   const expected=({'gpu':1,'cpu':2,'auto':1,'pill-loss':3,'host-loss':3,'no-device':3})[r.renderer];
   if(expected && island.length===1)assert.equal(p.endRenderer,expected,label);
  }
 }
 if(r.frames){
   assert.equal(r.frames.length,6);
   for(let [index,f] of r.frames.entries()){
    assert.equal(f.tether,[2,3,4,5,3,2][index],label);
    assert.equal(f.sha256,h(path.join(task,label,f.frame+'.png')));
    assert.equal(f.deadline,r.frames[0].deadline);
    assert.deepEqual(f.box,r.frames[0].box);
   }
   if(r.renderer==='pill-loss'||r.renderer==='host-loss')assert.ok(r.frames[3].popupGpui>0);
 }
 evidence.tests.push({label,checks:r.checks.length,mode:r.renderer,light:r.liquid,hash:h(path.join(task,label,'results.json')),
    first:island[0].initialRenderer,last:island[0].endRenderer,hardware:island[0].gpuiBodies,devices:island[0].gpuFailure});
}
for(let suffix of ['drag','solo','activity','reduced','light','pair2','solo2']){
 const r=read('tether/'+tag+'-'+suffix);
 assert.equal(r.exe,modes.qaExecutableSHA256);
 assert.equal(r.status,'PASS');assert.equal(r.frames,264);assert.deepEqual(r.fail,[]);
 assert.equal(r.backends.gpu.engine,'gpui_renderer_d3d11');
 assert.ok(r.backends.gpu.companionFrames>0&&r.backends.gpu.gpuiFrames===r.frames);
 evidence.timelines.push({suffix,kind:r.kind,effect:r.effect,scale:r.scale,frames:r.frames,hash:r.hash});
}
evidence.verifiedFrames=modes.classic.matched+modes.standard.matched+evidence.timelines.reduce((s,t)=>s+t.frames,0);
assert.equal(evidence.verifiedFrames,6556);
fs.writeFileSync(path.join(task,tag+'-verification.json'),JSON.stringify(evidence,null,2)+'\n',{flag:'wx'});
console.log(tag,delivery.exe,evidence.verifiedFrames,evidence.tests.length,evidence.desktopPairs);
