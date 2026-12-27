// Establish a control for the raster comparison by executing the original
// React scene in a fresh browser process with the same synthetic fixtures.
// Neither this output nor these frames are read by the native renderer.
import {readFileSync,writeFileSync} from 'node:fs';
import {createHash} from 'node:crypto';
import {join} from 'node:path';
import {createRequire} from 'node:module';
import assert from 'node:assert/strict';
import {difference} from '../../scripts/rust-parity/compare.mjs';
import {isDisposal} from '../../scripts/rust-parity/scope.mjs';
const {PNG}=createRequire(import.meta.url)('playwright-core/lib/utilsBundle');
const [root,alt,run,out]=process.argv.slice(2);
const sha=src=>createHash('sha256').update(src).digest('hex');
const data=file=>JSON.parse(readFileSync(file));
const captures=[root,alt].map(p=>data(join(p,'capture.json')));
const [a,b]=captures;
const drift=Object.keys(a.sha256).filter(k=>a.sha256[k]!==b.sha256[k]);
for(const field of ['commit','chrome','node','viewport','scale','preference','media','timezone','shadow']) assert.deepEqual(a[field],b[field],field);
const checkFile=(path,hash)=>{
  const bytes=readFileSync(path);
  assert.equal(sha(bytes),hash,path);
  return bytes;
};
for(const file of drift) {
  // These generated inputs are sometimes rewritten with the checkout EOL
  // convention after running the token generator. Verify both byte hashes.
  const lf=readFileSync(file,'utf8').replaceAll('\r\n','\n');
  assert.deepEqual([sha(lf),sha(lf.replaceAll('\n','\r\n'))].sort(),[a.sha256[file],b.sha256[file]].sort());
}
const totals=()=>({frames:0,exact:0,changed:0,absoluteError:0,alpha:0,rgb:0,visible:0,maxDelta:0});
const add=(stats,d)=>{
  stats.frames++;
  if(!d.changed)stats.exact++;
  for(const k of ['changed','absoluteError','alpha','rgb','visible']) stats[k]+=d[k];
  stats.maxDelta=Math.max(stats.maxDelta,d.maxDelta);
};
const all=totals(),required=totals(),accepted=totals(),candidate=totals();
const tracks=[];
assert.deepEqual(a.tracks.map(t=>t.name),b.tracks.map(t=>t.name));
for(const first of a.tracks) {
  const {name,timeline,frames}=first,other=b.tracks.find(t=>t.name===name);
  const dirs=[root,alt].map(base=>join(base,'temp',name));
  assert.equal(frames,other.frames);
  assert.equal(timeline,other.timeline,name+' input events');
  const [left,right]=dirs.map((dir,i)=>{
    checkFile(join(dir,'timeline.json'),timeline);
    const rows=data(join(dir,'browser.json'));
    assert.equal(sha(rows.map(r=>r.sha256).join('')),[first,other][i].reference);
    assert.equal(rows.length,frames);
    return rows;
  });
  const folder=join(root,'temp',run,name);
  const observed=data(join(folder,'pixels.json'));
  const changes=[],measurements=[],summary=totals();
  assert.equal(observed.length,frames);
  for(const [i,l] of left.entries()) {
    const r=right[i],waived=isDisposal(name,l.id.slice(5));
    assert.equal(l.id,r.id);
    assert.equal(l.now,r.now);
    assert.equal(l.id,observed[i].id);
    const keys=Object.keys(l).filter(k=>k!=='sha256'&&JSON.stringify(l[k])!==JSON.stringify(r[k]));
    if(keys.length)measurements.push({id:l.id,keys});
    let d,vsNative=observed[i];
    if(l.sha256===r.sha256){
      d=totals();
      // The visible count of two equal browser frames must come from the
      // browser image, never the (possibly different) Rust coverage union.
      const bytes=checkFile(join(dirs[0],'reference',l.id+'.png'),l.sha256);
      const image=PNG.sync.read(bytes);
      checkFile(join(dirs[1],'reference',r.id+'.png'),r.sha256);
      for(let n=3;n<image.data.length;n+=4)if(image.data[n])d.visible++;
    } else {
      const [orig,repeat]=[l,r].map((f,j)=>PNG.sync.read(checkFile(join(dirs[j],'reference',l.id+'.png'),f.sha256)));
      d=difference(orig,repeat);
      const native=PNG.sync.read(readFileSync(join(folder,l.id+'.png')));
      vsNative=difference(repeat,native);
      if(d.changed)changes.push({id:l.id,now:l.now,keys,waived,first:l.sha256,second:r.sha256,...d,
        nativeVsFirst:observed[i].changed,nativeVsSecond:vsNative.changed});
    }
    add(summary,d);
    add(all,d);
    add(waived?accepted:required,d);
    if(!waived)add(candidate,vsNative);
  }
  tracks.push({name,timeline,first:first.reference,second:other.reference,summary,changes,measurements});
  console.log(name,changes.length,summary.changed,measurements.length);
}
const record={scope:'Two captures of the original browser component. Rust was not used to generate either capture. Native vs repeat is a diagnostic only, with no waiver beyond the two disposal effects.',chrome:a.chrome,run,
  hashes:[root,alt].map(p=>sha(readFileSync(join(p,'capture.json')))),eolOnly:drift,all,required,accepted,candidate,tracks};
writeFileSync(out,JSON.stringify(record,null,2)+'\n',{flag:'wx'});
console.log({drift,required,candidate});
