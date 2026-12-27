// Offline metadata is generated for the exact locked Windows release build.
// Only license and notice text is included; local registry paths stay private.
const fs=require('node:fs'), path=require('node:path'), assert=require('node:assert/strict'),crypto=require('node:crypto');
const root = path.resolve(__dirname,'..');
const metadata=JSON.parse(fs.readFileSync(path.join(root,'temp/desktop-deps.json')));
const hash=data=>crypto.createHash('sha256').update(data).digest('hex');
const raw=f=>fs.readFileSync(f,'utf8').replace(/\r\n/g,'\n').trim();
const paper=new Map(),entries=[];
function add(text){
 const key=hash(text);
 if(!paper.has(key))paper.set(key,{i:paper.size+1,text});
 return paper.get(key).i;
}
const apache=add(raw('native-island/vendor/gpui_renderer_d3d11/LICENSE-APACHE'));
const taffy=raw(path.join(__dirname,'legal/taffy.txt'));
const mit=add(taffy.slice(taffy.indexOf('Permission is hereby granted')));
const fallback={taffy:add(taffy),seahash:mit,svg_fmt:apache,
 accesskit:apache,lyon_path:apache,lyon_geom:apache,profiling:apache,'profiling-procmacros':apache};
for(const p of metadata.packages){
 if(p.name==='samewave-island')continue;
 const dir=path.dirname(p.manifest_path);
 const files=fs.readdirSync(dir).filter(n=>/^(?:LICEN[SC]E|COPYING|NOTICE|COPYRIGHT)/i.test(n));
 const ids=files.map(n=>add(raw(path.join(dir,n))));
 if(!files.length){
    assert.ok(fallback[p.name],'No license recorded for '+p.name);
    ids.push(fallback[p.name]);
 }
 const attribution=p.authors.map(a=>a.replace(/<.*?>/g,'').trim()).filter(Boolean).join(', ');
 entries.push({name:p.name,version:p.version,license:p.license,repository:p.repository,
  files,copies:[...new Set(ids)],authors:attribution});
}
assert.ok(entries.some(e=>e.name==='gpui'&&e.version==='0.3.0'));
assert.ok(entries.some(e=>e.name==='gpui_renderer_d3d11'));
const lines=[
 'Samewave Island   /   Windows',
 'Third-party licenses and notices for the Rust build, including build dependencies.',
 'The component list comes from the Windows Cargo dependency graph.',
 'Repeated license texts are included once. Bracketed numbers refer to them.',
 'An entry without a bundled file uses a license identified by its Cargo manifest.',
 'The original Lucide artwork license is in LUCIDE-LICENSE.txt.',
 '',
 'The GPUI Windows rendering subpackage has a local integration extension.',
 'See GPUI-INTEGRATION.md for the upstream revision and changes.',
 'Taffy license follows the upstream source at d0ab9cf7344d702d2d24774d31e5237bde989c14.',
 '',
];
for(const p of entries){
 lines.push(p.name+' '+p.version+'   '+p.license+'   '+p.copies.map(x=>'['+x+']').join(' '));
 if(p.authors)lines.push('    '+p.authors);
 if(p.repository)lines.push('    '+p.repository);
 lines.push('');
}
for(const {i,text}of paper.values())lines.push('----------  ['+i+']  ----------','',text,'');
const result=lines.join('\n');
const filename=path.join(root,'temp','THIRD-PARTY-NOTICES.txt');
fs.writeFileSync(filename,result,{flag:'wx'});
const receipt={sha256:hash(result),components:entries.length,texts:paper.size,items:entries};
fs.writeFileSync(path.join(root,'dependencies.json'),JSON.stringify(receipt,null,2)+'\n',{flag:'wx'});
console.log(receipt.sha256,receipt.components,receipt.texts);
