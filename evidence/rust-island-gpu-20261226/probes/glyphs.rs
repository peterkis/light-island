#![allow(dead_code,unused)]
use std::{fs,path::Path as FilePath,collections::HashMap,sync::OnceLock};
use serde_json::{Value,json};
use tiny_skia::{PathBuilder,Path,Point,Color,Pixmap,Transform};
mod strokes;
mod draw;
mod icon_atlas;

fn compare(a:&Pixmap,b:&Pixmap)->[u32;3]{
 let mut n=0;let mut e=0;let mut peak=0;
 for (l,r) in a.pixels().iter().zip(b.pixels()){
   let diff=l.alpha().abs_diff(r.alpha()) as u32;
   n+=u32::from(diff>0);e+=diff;peak=peak.max(diff);
 }
 [n,e,peak]
}
fn main(){
 let dir=std::env::args().nth(1).unwrap();
 let folder=FilePath::new(&dir);
 let probes:Vec<(String,u32,u32,u8,Value)>=serde_json::from_str(include_str!("../assets/lucide.json")).unwrap();
 let mut rows=Vec::new();
 let mut tested=std::collections::HashSet::new();
 for (name,size,color,stroke,_) in probes{
    if (color&255)!=255 || !tested.insert((name.clone(),size,stroke)){continue}
    let mut target=Pixmap::new(size,size).unwrap();
    let icon=icon_atlas::lookup(&name,size,f64::from(stroke)*0.25,color).unwrap();
    for texture in icon {
        target.draw_pixmap(0,0,texture.as_ref(),&Default::default(),Transform::identity(),None);
    }
    let mut raw=Pixmap::new(size,size).unwrap();
    let scale=size as f32/24.;
    let mut b=strokes::Brush::new(&mut raw,None,Transform::from_scale(scale,scale),Color::WHITE,(0,0));
    b.icon(&icons()[&name],f64::from(stroke)*0.25,matches!(name.as_str(),"timer"|"phone-forwarded"));
    let [n,e,peak]=compare(&raw,&target);
    rows.push(json!({"name":name,"size":size,"n":n,"e":e,"peak":peak,"p":"icons"}));
 }
 let file=folder.join("synthetic.json");
 if file.is_file(){
    let tests:Value=serde_json::from_slice(&fs::read(file).unwrap()).unwrap();
    let img=Pixmap::load_png(folder.join("synthetic.png")).unwrap();
    for (i,job) in tests.as_array().unwrap().iter().enumerate(){
       let name=job["name"].as_str().unwrap();
       let size=job["size"].as_f64().unwrap();
       let side=job["base"].as_f64().unwrap();
       let x=job["x"].as_f64().unwrap();let y=job["y"].as_f64().unwrap();
       let stroke=job["stroke"].as_f64().unwrap();
       let (l,t)=((i%24*64)as i32,(i/24*64)as i32);
       let target=img.clone_rect(tiny_skia::IntRect::from_xywh(l,t,64,64).unwrap()).unwrap();
       let mut raw=Pixmap::new(64,64).unwrap();
       let scale=(size/side)as f32;
       let mut b=strokes::Brush::new(&mut raw,None,Transform::from_row(scale,0.,0.,scale,x as f32,y as f32),Color::WHITE,(l,t));
       let mut batch="symbols";
       if name.starts_with("arc") {
           batch="ring";
           let ratio=job["ratio"].as_f64().unwrap();
           b.ring(side/2.,side/2.,job["radius"].as_f64().unwrap(),stroke,ratio,job["dash"]==true);
       }else if name=="menu"{
           let mut p=PathBuilder::new();
           p.move_to(3.,5.);p.line_to(7.,9.);p.line_to(11.,5.);
           b.miter(&p.finish().unwrap(),2.);
       }else{
           b.icon(&icons()[name],stroke,matches!(name,"timer"|"phone-forwarded"));
       }
       let [n,e,peak]=compare(&raw,&target);
       rows.push(json!({"name":name,"i":i,"size":size,"n":n,"e":e,"peak":peak,"p":batch}));
    }
 }
 println!("{}",serde_json::to_string(&rows).unwrap());
}
