// Build an isolated Rust witness from the checked-out renderer. No image is used
// as input. The control uses full-sized scratch buffers and rerasterizes each
// clock character. The candidate follows the unmodified release rendering path.
const fs=require("fs"),crypto=require('crypto'),path=require('path');
const out=path.resolve(process.argv[2]);
fs.mkdirSync(out);
for (let folder of ['src','assets']) fs.cpSync('native-island/'+folder,out+'/'+folder,{recursive:true});
const hash=file=>crypto.createHash('sha256').update(fs.readFileSync(file)).digest('hex');
const replace=(file,edits)=>{
 let text=fs.readFileSync(out+'/'+file,'utf8');
 for(let [from,to] of edits){if(!text.includes(from))throw Error('Missing '+from);text=text.replace(from,to)}
 fs.writeFileSync(out+'/'+file,text);
};
const sources=['src/scene.rs','src/draw.rs','src/typeface.rs','src/content/feedback.rs','src/parity.rs','src/window/surface.rs'];
fs.writeFileSync(path.join(out,'sources.json'),JSON.stringify(Object.fromEntries(sources.map(f=>[f,hash('native-island/'+f)])),null,2));
replace('src/scene.rs',[
 ['pub struct Scene {','pub struct Scene { pub control: bool,'],
 ['raster_height(&f, env)','if self.control { env.height } else {raster_height(&f,env)}'],
 ['self.frame = f;','self.frame = f; if self.control { self.feedback.clock_glyphs=Default::default(); }']
]);
replace('src/draw.rs',[['if self.t.clock {','if self.t.clock && !crate::bypass() {']]);
replace('src/content/feedback.rs', [['if let Some((em, advance)) = c.feedback.slots.advance {','if let Some((em, advance)) = c.feedback.slots.advance.filter(|_| !crate::bypass()) {']]);
replace('src/parity.rs',[
 ['let mut scene = Scene::default();',`let mut scene = Scene::default(); let mut reference = Scene::default(); reference.control=true;
 let mut dib=vec![u32::MAX; (width * height) as usize];let mut old=dib.len();`],
 ['let ink = Ink {','let ink = || Ink {'],
 ['let render = scene.paint(&state, &env, layout, ink);',`crate::BYPASS.store(true,std::sync::atomic::Ordering::Relaxed);
 let before=reference.paint(&state,&env,layout,ink());
 crate::BYPASS.store(false,std::sync::atomic::Ordering::Relaxed);
 let render=scene.paint(&state,&env,layout,ink());
 assert_eq!(render.next_ms,before.next_ms,"wake time {id}");
 assert_eq!(render.polygons,before.polygons,"outlines {id}");
 assert_eq!(render.sample,before.sample,"sampling {id}");
 assert_eq!(scene.hits,reference.hits,"hits {id}");
 assert_eq!(scene.scroll_max,reference.scroll_max,"extent {id}");
 let all=before.pixmap.unwrap();
 `],
 ['let file = output.join(format!("{id}.png"));',`crate::write_pixels(&mut dib,&mut old,&bitmap);
 if let Some(i)=dib.iter().zip(all.pixels()).position(|(&dst,p)|dst!=u32::from_le_bytes([p.blue(),p.green(),p.red(),p.alpha()])){panic!("at {id}, pixel {i} differs");}
 geometry.push(json!({"id":id,"rows":bitmap.height(),"height":all.height(),"width":all.width()}));
 continue;
 let file = output.join(format!("{id}.png"));`]
]);
const probe=fs.readFileSync(path.join(__dirname,'shell.rs'),'utf8');
const win=fs.readFileSync('native-island/src/window/surface.rs','utf8');
fs.writeFileSync(out+'/src/probe.rs',probe+'\nstatic BYPASS:std::sync::atomic::AtomicBool=std::sync::atomic::AtomicBool::new(false); fn bypass()->bool{BYPASS.load(std::sync::atomic::Ordering::Relaxed)}\n'+win.slice(win.indexOf('fn write_pixels('),win.indexOf('impl Surface {')));

