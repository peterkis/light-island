// Compare the new architecture to the pre-migration, uncommitted 35th
// round. Reuse recorded clocks and poses. Never write in a reference run.
import {readFileSync, writeFileSync, mkdirSync, existsSync, readdirSync} from 'node:fs';
import {createHash} from 'node:crypto';
import {execFileSync} from 'node:child_process';
import {resolve, join, sep} from 'node:path';
import {createRequire} from 'node:module';
import {fileURLToPath} from 'node:url';
import assert from 'node:assert/strict';
import {difference} from './compare.mjs';

const {PNG} = createRequire(import.meta.url)('playwright-core/lib/utilsBundle');
const root=fileURLToPath(new URL('../..',import.meta.url));
const [binary,path,expected,archive='evidence/rust-island-gpu-20261226']=process.argv.slice(2);
assert.ok(binary&&path&&expected,'verify-hybrid.mjs EXE NEW_EVIDENCE_DIR QA_SHA256 [ARCHIVE]');
const exe=resolve(binary),out=resolve(path),baseline=resolve(archive);
assert.ok(out.startsWith(join(root,'evidence')+sep)&&!existsSync(out)&&!out.startsWith(baseline+sep));
const read=file=>JSON.parse(readFileSync(file,'utf8'));
const sha=data=>createHash('sha256').update(data).digest('hex');
const digest=file=>sha(readFileSync(file));
assert.equal(digest(exe),expected.toLowerCase());
const meta=join(baseline,'gpui35-modes.json');
const prior=read(meta);
assert.equal(prior.tag,'gpui35');
const temp=join(baseline,'parity','temp');
const result={
  status:'RED',start:new Date(),exe,qaExecutableSHA256:digest(exe),archive:baseline,
  referenceMetadataSHA256:digest(meta),previousQAExecutable:prior.qaExecutableSHA256,
  scriptSHA256:digest(fileURLToPath(import.meta.url)),
  tracks:[],frames:0,exact:0,geometryExact:0,changedPixels:0,bytesIdentical:0,
  scope:'Regression against archived Rust pixels and geometry. No claim of screen delivery or identity with WebView2.'
};
mkdirSync(out,{recursive:true});
const save=()=>writeFileSync(join(out,'results.json'),JSON.stringify(result,null,2)+'\n');
function compare(name,renderer,effects,timeline,old){
  const dest=join(out,'temp',name,renderer);
  assert.ok(!existsSync(dest));
  const before=read(join(old,'renderer.json'));
  assert.equal(before.effects,effects);
  assert.equal(before.renderer,renderer);
  const {frames,scale}=read(timeline);
  const record={name,renderer,effects,scale,baseline:old,timelineSHA256:digest(timeline),
    frames:frames.length,exact:0,geometryExact:0,bytesIdentical:0,differences:[]};
  result.tracks.push(record);
  execFileSync(exe,['--render-parity',timeline,dest],{windowsHide:true,timeout:300000,
    env:{...process.env,SAMEWAVE_PARITY_RENDERER:renderer,SAMEWAVE_PARITY_EFFECTS:effects}});
  const now=record.observed=read(join(dest,'renderer.json'));
  assert.equal(now.renderer,renderer);
  assert.equal(now.effects,effects);
  assert.deepEqual(now,before,'Rendering path or submission counts changed');
  const original=read(join(old,'geometry.json'));
  const current=read(join(dest,'geometry.json'));
  assert.equal(original.length,frames.length);
  assert.equal(current.length,frames.length);
  assert.equal(new Set(frames.map(frame=>frame.id)).size,frames.length);
  const hb=createHash('sha256'),ha=createHash('sha256');
  for(const [i,frame] of frames.entries()){
    const {id}=frame;
    assert.match(id,/^[a-zA-Z0-9_-]+$/);
    assert.equal(id,current[i].id);
    assert.equal(id,original[i].id);
    const a=readFileSync(join(old,id+'.png')),b=readFileSync(join(dest,id+'.png'));
    hb.update(sha(a));
    ha.update(sha(b));
    const geom=JSON.stringify(original[i])===JSON.stringify(current[i]);
    if(geom){record.geometryExact++;result.geometryExact++;}
    let delta;
    if(a.equals(b)){record.bytesIdentical++;result.bytesIdentical++;}
    else delta=difference(PNG.sync.read(a),PNG.sync.read(b));
    if(!delta?.changed){record.exact++;result.exact++;}
    if(!geom||delta?.changed)record.differences.push({id,geometry:!geom,delta});
    result.changedPixels+=delta?.changed??0;
    result.frames++;
  }
  record.orderedImagesSHA256={before:hb.digest('hex'),after:ha.digest('hex')};
  record.geometrySHA256={before:digest(join(old,'geometry.json')),after:digest(join(dest,'geometry.json'))};
  console.log(name,renderer,record.exact,'/',frames.length,'geometry',record.geometryExact);
  save();
}
try{
  for(const renderer of ['cpu','gpu']){
    for(const style of ['classic','standard']){
      const tag=prior[style];
      const ref=join(temp,renderer==='cpu'?tag.cpu:tag.run);
      const group=prior[style].tracks;
      assert.equal(group.length,8);
      for(const track of group){
        const timeline=join(temp,track.name,'timeline.json');
        compare(style+'-'+track.name,renderer,style,timeline,join(ref,track.name));
      }
      // Track summaries exclude the 75 disposal frames. The recorded
      // timelines include them and regression checks still cover all of them.
      assert.equal(group.reduce((n,t)=>n+t.frames,0),tag.required.frames);
      assert.equal(tag.required.frames+tag.accepted.frames,2354);
      assert.equal(result.tracks.slice(-group.length).reduce((n,t)=>n+t.frames,0),2354);
    }
    const root=join(baseline,'temp','tether');
    const cases=readdirSync(root).filter(id=>id.startsWith('gpui35-'));
    assert.equal(cases.length,7);
    for(const id of cases){
      const folder=join(root,id);
      const ref=join(folder,renderer);
      compare(id,renderer,read(join(ref,'renderer.json')).effects,join(folder,'timeline.json'),ref);
    }
  }
  assert.equal(result.frames,2*(2354*2+264*7));
  assert.equal(result.exact,result.frames,'New pixel differences');
  assert.equal(result.geometryExact,result.frames,'New geometry differences');
  assert.equal(digest(exe),result.qaExecutableSHA256);
  result.status='PASS';
}catch(error){
  result.error=String(error);
  throw error;
}finally{
  result.end=new Date();
  save();
}
