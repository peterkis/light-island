#![allow(dead_code,unused)]
use std::{cell::RefCell,fs,path::Path,collections::{BTreeMap,HashMap}};
use serde_json::{Value,json};
use tiny_skia::{Point,Pixmap};
mod silhouette;
mod motion;
mod draw;
type Key=[i32;7];
thread_local!{
 static TRIANGLES:RefCell<Vec<Key>>=const{RefCell::new(Vec::new())};
}
fn triangle(a:Point,b:Point,c:Point,inside:bool){
 TRIANGLES.with(|v|v.borrow_mut().push([(a.x*4.)as i32,(a.y*4.)as i32,(b.x*4.)as i32,(b.y*4.)as i32,(c.x*4.)as i32,(c.y*4.)as i32,inside as i32]));
}
fn decode(file:&Path)->Vec<u8>{
 let mut d=png::Decoder::new(fs::File::open(file).unwrap()).read_info().unwrap();
 let mut raw=vec![0;d.output_buffer_size()];d.next_frame(&mut raw).unwrap();raw
}
#[derive(Default)]
struct Hist{n:usize,miss:usize,errors:BTreeMap<[u8;2],usize>,examples:Vec<(String,String,usize,usize)>}
fn main(){
 let root=std::env::args().nth(1).unwrap();
 let root=Path::new(&root);
 let mut table:BTreeMap<Vec<Key>,Hist>=BTreeMap::new();
 let mut compared=0;let mut total=0;
 for name in ["timer","reverse","activity","dock","lab","reduced","swipe","stack"]{
   let load=|file:&Path|serde_json::from_slice::<Value>(&fs::read(file).unwrap()).unwrap();
   let meta=load(&root.join("run-2026-12-26T02-31-25-898Z").join(name).join("geometry.json"));
   let inputs=load(&root.join(name).join("timeline.json"));
   let mut previous:Option<Value>=None;
   for (i,record) in meta.as_array().unwrap().iter().enumerate(){
     let pose=&record["frame"];let s=&pose["shape"];
     let id=record["id"].as_str().unwrap();
     if pose["opacity"].as_f64()!=Some(1.)||id.ends_with("burn")||inputs["frames"][i]["rim"]==true||s==previous.as_ref().unwrap_or(&Value::Null){continue}
     previous=Some(s.clone());
     let num=|key:&str|s[key].as_f64().unwrap();
     let g=motion::Shape{width:num("width"),height:num("height"),radius:num("radius"),ear:num("ear"),top:num("top"),shift:num("shift"),satellite:num("satellite"),neck:s["neck"].as_bool().unwrap()};
     let (x,y)=(record["origin"][0].as_f64().unwrap(),record["origin"][1].as_f64().unwrap());
     let mut img=Pixmap::new(768,(y+g.height+3.).ceil() as u32).unwrap();
     silhouette::paint_shell(&mut img,&g,&g.paths(),(x,y),1.,false,None);
     let tri=TRIANGLES.with(|v|std::mem::take(&mut *v.borrow_mut()));
     let original=decode(&root.join(name).join("reference").join(format!("{id}.png")));
     let mut samples=HashMap::<(usize,usize),Vec<Key>>::new();
     for [ax,ay,bx,by,cx,cy,inside] in tri{
       let area=(bx-ax)*(cy-ay)-(by-ay)*(cx-ax);
       if area==0 {continue}
       let orient=area.signum();
       for j in (ay.min(by).min(cy)/4).max(0)..=(ay.max(by).max(cy)/4).min(img.height() as i32-1){
         for i in (ax.min(bx).min(cx)/4).max(0)..=(ax.max(bx).max(cx)/4).min(767){
            let (u,v)=(i*4+2,j*4+2);
            let (x,y,l,m,p,q)=(ax-u,ay-v,bx-u,by-v,cx-u,cy-v);
            let ab=x*m-y*l;let bc=l*q-m*p;let ca=p*y-q*x;
            if ab*orient<=0|| ab==area || bc*orient<0 || ca*orient<0 {continue}
            let w=ab.abs();
            if (w*510)%area.abs()!=0 || (w*510/area.abs())%2==0 {continue}
            samples.entry((i as usize,j as usize)).or_default().push([x,y,l,m,p,q,inside]);
         }
       }
     }
     for ((x,y),set) in samples {
       let index=768*y+x;
       let target=&original[4*index..4*index+4];
       let alpha=img.data()[4*index+3];
       if target[0]!=0||target[1]!=0||target[2]!=0||target[3].abs_diff(alpha)>1 {continue}
       if alpha==0||alpha==255 {continue}
       let row=table.entry(set).or_default();
       row.n+=1;
       total+=1;
       *row.errors.entry([alpha,target[3]]).or_default()+=1;
       if target[3]!=alpha {
          row.miss+=1;
          if row.examples.len()<2 {row.examples.push((name.to_string(),id.to_string(),x,y));}
       }
     }
     compared+=1;
   }
 }
 let rows=table.into_iter().map(|(tri,v)|json!({"tri":tri,"n":v.n,"d":v.miss,"values":v.errors.into_iter().collect::<Vec<_>>(),"examples":v.examples})).collect::<Vec<_>>();
 eprintln!("triangles in {compared} unique poses, {total} samples, {} groups",rows.len());
 println!("{}",serde_json::to_string(&rows).unwrap());
}
