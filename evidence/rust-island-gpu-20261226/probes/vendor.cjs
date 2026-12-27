const fs=require('fs'),path=require('path'),crypto=require('crypto'),assert=require('assert/strict');
const list=JSON.parse(fs.readFileSync(__dirname+'/gpui-original.json'));
const paths=Object.fromEntries(list.map(r=>[r.file.slice(2).replaceAll('\\','/'),r.sha256.toLowerCase()]));
const root='native-island/vendor/gpui_renderer_d3d11/';
const digest=b=>crypto.createHash('sha256').update(b).digest('hex');
function hashMaybe(bytes,expected){
 for(let b of [bytes,Buffer.from(bytes.toString('utf8').replaceAll('\r\n','\n')),Buffer.from(bytes.toString('utf8').replace(/\r?\n/g,'\r\n'))])if(digest(b)===expected)return expected;
 return digest(bytes);
}
for(const file in paths){
 let data=fs.readFileSync(file);
 if(file===root+'src/directx_renderer.rs'){
  const normalized=data.toString('utf8').replaceAll('\r\n','\n');
  const marker='// Samewave modification: expose a final pass on the native render target.\nmod interop;\n\n';
  assert.ok(normalized.includes(marker));data=Buffer.from(normalized.replace(marker,''));
 }
 assert.equal(hashMaybe(data,paths[file]),paths[file],file);
}
for(const file of ['src/directx_renderer/interop.rs','README.md'])assert.ok(fs.existsSync(root+file));
const source=fs.readFileSync(root+'src/directx_renderer/interop.rs','utf8');assert.match(source,/self\.render\(scene,/);assert.match(source,/self\.present\(\)/);
console.log('Vendor validated against',list.length,'registry files, local extension',digest(source));
