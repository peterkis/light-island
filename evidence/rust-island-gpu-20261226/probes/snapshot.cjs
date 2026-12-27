const fs=require('node:fs'),path=require('node:path'),crypto=require('node:crypto'),exec=require('node:child_process').execFileSync;
const dir=path.resolve(__dirname,'..'),base=path.join(dir,'parity'),prev='evidence/rust-island-vector-20261213/parity',id='run-2026-12-13T02-29-55-118Z';
const hash=f=>crypto.createHash('sha256').update(fs.readFileSync(f)).digest('hex');
const copy=(a,b)=>{if(fs.existsSync(b)){if(hash(a)!==hash(b))throw Error(b);return;}fs.mkdirSync(path.dirname(b),{recursive:true});fs.copyFileSync(a,b,fs.constants.COPYFILE_EXCL);if(hash(a)!==hash(b))throw Error(a)};
function files(d){return fs.readdirSync(d,{withFileTypes:true}).flatMap(x=>x.isDirectory()?files(d+'/'+x.name):[d+'/'+x.name]);}
const list=[...files('native-island/src'),...files('native-island/assets'),...files('scripts/rust-parity'),'native-island/Cargo.toml','native-island/Cargo.lock','native-island/build.rs','scripts/compare-island-performance.py','scripts/qa-native-rust.py','scripts/rust-parity.mjs','scripts/generate-native-icon-phases.mjs','scripts/generate-native-icons.mjs','scripts/desktop-app.mjs','docs/RUST-ISLAND.md'];
const tag=process.argv[2];
// The current renderer also imports platform, window and shadow code
// shared with the archive. Include it and all release inputs in new trees.
if(/^gpui\d+$/.test(tag)&&Number(tag.slice(4))>=34){
  for(const p of ["src-tauri/src/clinical_region.rs","src-tauri/src/platform_motion.rs","src-tauri/src/shadow_raster.rs","scripts/rust-performance-reference.rs","src/clinical/tokens.json","src-tauri/icons/icon.ico","src-tauri/icons/32x32.png","native-island/icon.rc","native-island/LUCIDE-LICENSE","package.json","scripts/start-prototype.ps1","start-prototype.cmd"])if(!list.includes(p))list.push(p);
}
if(tag!=='start')list.push(...files('native-island/examples'),...files('native-island/tests'),...files('native-island/vendor'),'native-island/rust-toolchain.toml','scripts/island_gpu_counters.py','scripts/generate-native-coverage.mjs');
const filesums=Object.fromEntries(list.map(f=>[f,hash(f)]));
if(!tag||!/^[\w-]+$/.test(tag))throw Error('tag');
if(tag==='start'){
 for(const f of list)copy(f,path.join(dir,'temp','original-tree',f));
 const src=[...files(prev+'/temp'),prev+'/capture.json',prev+'/'+id+'.json',prev+'/'+id+'-scope.json'];
 for(let f of src)copy(f,base+f.slice(prev.length));
 const capture=JSON.parse(fs.readFileSync(base+'/capture.json'));
 let count=0;
 for(let {name,timeline,reference} of capture.tracks){
  const p=base+'/temp/'+name+'/';
  if(hash(p+'timeline.json')!==timeline)throw Error(name);
  const frames=JSON.parse(fs.readFileSync(p+'browser.json'));
  const aggregate=crypto.createHash('sha256');
  for(let {id,sha256} of frames){if(hash(p+'reference/'+id+'.png')!==sha256)throw Error(id);count++;aggregate.update(sha256)}
  if(aggregate.digest('hex')!==reference)throw Error(name);
 }
 for(let [f,h] of Object.entries(capture.sha256))if(hash(f)!==h){
  if(!['src/clinical/lab-reader/tokens.json','src/clinical/tokens.json','src/clinical/tokens.css'].includes(f)||crypto.createHash('sha256').update(fs.readFileSync(f,'utf8').replaceAll('\r\n','\n')).digest('hex')!==h)throw Error(f);
  console.log(f,'line endings only');
 }
 console.log('reference',count,'frames verified',hash(base+'/capture.json'));
}
const out=path.join(dir,tag+'-tree.json');
fs.writeFileSync(out,JSON.stringify({base:exec('git',['rev-parse','HEAD'],{encoding:'utf8'}).trim(),sha256:filesums},null,2)+'\n',{flag:'wx'});
console.log(tag,list.length,hash(out));
