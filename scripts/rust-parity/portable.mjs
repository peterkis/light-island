// Export a portable offline review. Reference bytes never enter the Rust binary.
import assert from 'node:assert/strict';
import {createHash} from 'node:crypto';
import {readFileSync,writeFileSync} from 'node:fs';
import {join} from 'node:path';

const [root,run,destination]=process.argv.slice(2);
assert.ok(root && destination && /^run-[\dTZ-]+$/.test(run),
  'Expected <capture-root> <run-id> <new-output.html>');
const folder=join(root,'temp',run);
const html=readFileSync(join(folder,'viewer.html'),'utf8');
const summary=JSON.parse(readFileSync(join(root,run+'.json'),'utf8'));
const items={},unique=new Map(),images=[];
function embed(path) {
  if (Object.hasOwn(items,path)) return;
  const raw=readFileSync(join(folder,path));
  const id=createHash('sha256').update(raw).digest('hex');
  if (!unique.has(id)) {
    unique.set(id,images.length);
    images.push(raw.toString('base64'));
  }
  items[path]=unique.get(id);
}
for (const {name,steps} of summary.tracks) {
  assert.match(name,/^[a-z0-9-]+$/);
  const rows=JSON.parse(readFileSync(join(folder,name,'pixels.json'),'utf8'));
  for (const {id} of rows) {
    assert.match(id,/^[a-z0-9-]+$/);
    embed('../'+name+'/reference/'+id+'.png');
    embed(name+'/'+id+'.png');
  }
  for (const {worst,last} of steps) {
    for (const id of [worst,last]) {
      assert.match(id,/^[a-z0-9-]+$/);
      embed(name+'/'+id+'-comparison.png');
    }
  }
}
const resources=`<script>
const files=${JSON.stringify(items)},images=${JSON.stringify(images)};
const localImage=path=>'data:image/png;base64,'+images[files[path]];
</script>`;
const output=html.replace('<script>',()=>resources+'<script>')
  .replaceAll(/(el\('(?:ref|rust|diff)'\)\.src)=([^;]+);/g,'$1=localImage($2);');
assert.equal(output.match(/\.src=localImage\(/g)?.length,3);
writeFileSync(destination,output,{flag:'wx'});
console.log({file:destination,frames:summary.summary.frames,paths:Object.keys(items).length,uniqueImages:images.length});

