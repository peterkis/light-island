// Audit what the exact frame count represents: repeated samples, fully
// transparent frames, black silhouettes and frames containing visible RGB.
import {readFileSync,writeFileSync} from 'node:fs';
import {join} from 'node:path';
import {createRequire} from 'node:module';
import {createHash} from 'node:crypto';
import assert from 'node:assert/strict';
const {PNG}=createRequire(import.meta.url)('playwright-core/lib/utilsBundle');
const [path,run]=process.argv.slice(2);
const load=file=>JSON.parse(readFileSync(file,'utf8'));
assert.match(run,/^run-[\dTZ-]+$/);
const result=load(join(path,run+'.json'));
const audit={run,sha256:result.sha256,frames:0,alphaExact:0,transparent:0,blackOnly:0,visibleColor:0,exact:0,worst:null,tracks:[]};
const distinct=new Set();
for (const {name,frames} of result.tracks) {
  assert.match(name,/^[a-z0-9-]+$/);
  const source=join(path,'temp',name),out=join(path,'temp',run,name);
  const reference=load(join(source,'browser.json')),rows=load(join(out,'pixels.json'));
  assert.equal(rows.length,frames);
  const track={name,frames,alphaExact:0,transparent:0,blackOnly:0,visibleColor:0};
  for (const [i,{id,changed,alpha,visible}] of rows.entries()) {
    assert.equal(reference[i].id,id);
    assert.match(id,/^[a-z0-9-]+$/);
    audit.frames++;
    if (!alpha) {audit.alphaExact++;track.alphaExact++;}
    if (!audit.worst || changed>audit.worst.changed) audit.worst={name,id,changed};
    if (changed) continue;
    const file=readFileSync(join(source,'reference',id+'.png'));
    const hash=createHash('sha256').update(file).digest('hex');
    assert.equal(hash,reference[i].sha256);
    const original=PNG.sync.read(file),candidate=PNG.sync.read(readFileSync(join(out,id+'.png')));
    assert.equal(original.width,candidate.width);
    assert.equal(original.height,candidate.height);
    assert.ok(original.data.equals(candidate.data));
    let kind='transparent';
    for (let offset=0;offset<original.data.length;offset+=4) {
      const b=original.data;
      if (!b[offset+3]) continue;
      if (b[offset]||b[offset+1]||b[offset+2]) {kind='visibleColor';break;}
      kind='blackOnly';
    }
    assert.equal(kind==='transparent',!visible);
    track[kind]++; audit[kind]++; audit.exact++;
    distinct.add(hash);
  }
  audit.tracks.push(track);
}
assert.equal(audit.frames,result.summary.frames);
assert.equal(audit.exact,result.summary.exact);
audit.distinctExactPngs=distinct.size;
writeFileSync(join(path,run+'-exact.json'),JSON.stringify(audit,null,2)+'\n',{flag:'wx'});
console.log(audit);
