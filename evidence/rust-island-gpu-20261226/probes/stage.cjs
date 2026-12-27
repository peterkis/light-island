// Disposable CPU/GPU diagnostic binary. The delivery tree and its Cargo
// manifest are never changed by this probe. Only the probe decodes
// reference PNGs. The application always renders before the comparison.
const fs=require("fs"),path=require('path'),crypto=require('crypto');
const base=path.resolve(__dirname,'../temp/probe');
const put=(p,src)=>{
  let file=path.join(base,p);
  if(typeof src==='string')src=Buffer.from(src);
  if(fs.existsSync(file)&&fs.readFileSync(file).equals(src))return;
  fs.mkdirSync(path.dirname(file),{recursive:true});fs.writeFileSync(file,src);
};
const list=d=>fs.readdirSync(d,{withFileTypes:true}).flatMap(e=>e.isDirectory()?list(d+'/'+e.name):[d+'/'+e.name]);
const root='native-island/';
for(let file of [...list(root+'src'),...list(root+'assets'),root+'build.rs',root+'icon.rc','src-tauri/src/clinical_region.rs','src-tauri/src/platform_motion.rs','src-tauri/src/shadow_raster.rs','src-tauri/icons/32x32.png','src-tauri/icons/icon.ico','src/clinical/tokens.json']) {
 if(file.endsWith('parity.rs'))continue;
 put(file,fs.readFileSync(file));
}
let manifest=fs.readFileSync(root+'Cargo.toml','utf8').replace('name = "samewave-island"','name = "island-offscreen-check"').replace('"vendor/gpui_renderer_d3d11"',JSON.stringify(path.relative(base+'/'+root,path.resolve(root+'vendor/gpui_renderer_d3d11')).replaceAll('\\','/')));
put(root+'Cargo.toml',manifest);
put(root+'Cargo.lock',fs.readFileSync(root+'Cargo.lock','utf8').replace('name = "samewave-island"','name = "island-offscreen-check"'));
let src=fs.readFileSync(root+'src/parity.rs','utf8');
let start=src.indexOf('        // Reconstruct'),end=src.indexOf('    }\n    fs::write(output.join("geometry.json")',start);
if(start<0||end<0)throw Error('Unknown offline renderer output');
let probe='        let _ = origin;\n'+fs.readFileSync(path.join(__dirname,'measure.rs'),'utf8');
put(root+'src/parity.rs',src.slice(0,start)+probe+src.slice(end));
const files=list(base+'/'+root+'src');
const sum=crypto.createHash('sha256');for(let f of files.sort())sum.update(fs.readFileSync(f));console.log('staged isolated measurement',sum.digest('hex'));
