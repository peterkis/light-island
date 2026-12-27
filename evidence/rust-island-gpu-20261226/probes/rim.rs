#![allow(dead_code,unused_imports)]
mod motion;
mod silhouette;
use std::{fs,path::Path};
use serde_json::Value;
fn decode(path:&Path) ->Vec<u8>{
 let mut reader=png::Decoder::new(fs::File::open(path).unwrap()).read_info().unwrap();
 let mut data=vec![0;reader.output_buffer_size()];
 let info=reader.next_frame(&mut data).unwrap();
 assert_eq!(info.color_type,png::ColorType::Rgba);
 data
}
fn main(){
 let path=std::env::args().nth(1).unwrap();
 let root=Path::new(&path);
 let dir=root.join("run-2026-12-26T00-52-15-330Z/dock");
 let geometry:Value=serde_json::from_slice(&fs::read(dir.join("geometry.json")).unwrap()).unwrap();
 let q=|x:&Value|x.as_f64().unwrap();
 let f=motion::Motion::default().update(motion::Layout::default(),0.);
 let mut idle=tiny_skia::Pixmap::new(768,90).unwrap();
 let (x,y)=f.origin(768.);
 silhouette::paint_shell(&mut idle,&f.shape,&f.shape.paths(),(x,y),1.,true,None);
 let idle_match=idle.data().iter().fold(0xcbf29ce484222325u64,|h,&v|(h^v as u64).wrapping_mul(0x100000001b3))==0x324920e4f22ab77d;
 let mut count=0;
 let mut sum=0;let mut alpha=0;let mut err=0;
 let mut rows=Vec::new();
 for i in 47..124{
    let input=&geometry[i];
    let id=input["id"].as_str().unwrap();
    let g=&input["frame"]["shape"];
    let shape=motion::Shape{width:q(&g["width"]),height:q(&g["height"]),radius:q(&g["radius"]),ear:q(&g["ear"]),top:q(&g["top"]),satellite:0.,shift:0.,neck:false};
    let x=q(&input["origin"][0]);let y=q(&input["origin"][1]);
    let mut image=tiny_skia::Pixmap::new(768,500).unwrap();
    silhouette::paint_shell(&mut image,&shape,&shape.paths(),(x,y),1.,true,None);
    let target=decode(&root.join(format!("dock/reference/{id}.png")));
    let mut delta=0;let mut e=0;let mut al=0;
    let mut points=Vec::new();
    for (k,p) in image.pixels().iter().enumerate(){
        let b=&target[k*4..k*4+4];
        // Isolate the rim. Interior labels and controls are out of scope.
        if b[3]==255 && (b[0]!=b[1] || b[0]!=b[2] || b[0]>24){continue}
        if p.alpha()==255&&b[3]==255{
            let x=k%768;let y=k/768;
            if !((y.saturating_sub(1))..=(y+1).min(499)).any(|j|(x.saturating_sub(1)..=(x+1).min(767)).any(|i|image.pixels()[768*j+i].alpha()<255)) {continue}
        }
        let a=p.alpha();
        let value=if a==0{0}else{((p.red() as f32*(1./255.))*(1./(a as f32*(1./255.)))*255.).round_ties_even() as u8};
        if a==b[3]&&value==b[0]{continue}
        delta+=1; al+=i32::from(a!=b[3]);
        e+=3*i32::from(value.abs_diff(b[0]))+i32::from(a.abs_diff(b[3]));
        if points.len()<16{points.push((k%768,k/768,b[0],b[3],value,a));}
    }
    if delta==0{count+=1;}
    sum+=delta;err+=e;alpha+=al;
    rows.push(serde_json::json!({"id":id,"n":delta,"e":e,"al":al,"p":points}));
 }
 println!("{}",serde_json::json!({"exact":count,"idle":idle_match,"sum":sum,"error":err,"alpha":alpha,"rows":rows}));
}
