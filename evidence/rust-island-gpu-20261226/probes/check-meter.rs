#![allow(dead_code,unused)]
use tiny_skia::{Pixmap,Transform,Color};
use std::{fs,env,path::Path};
use serde_json::{Value,json};
mod strokes;
mod easing;
fn main(){
  let args:Vec<_>=env::args().collect();
  let dir=Path::new(&args[1]);
  let jobs:Value=serde_json::from_slice(&fs::read(dir.join("cases.json")).unwrap()).unwrap();
  let reference=Pixmap::load_png(dir.join("paths.png")).unwrap();
  let mut all=vec![];
  let mode=args.get(3).map(String::as_str).unwrap_or("");
  for job in jobs["checks"].as_array().unwrap(){
     let ms=job["ms"].as_f64().unwrap();
     let x=job["x"].as_i64().unwrap() as u32;
     let y=job["y"].as_i64().unwrap() as u32;
     let side=job["size"].as_i64().unwrap() as u32;
     let s=side as f32/24.;
     let len=30.*easing::cubic_bezier(ms/450.,0.25,0.1,0.25,1.);
     let css=30.-job["offset"].as_f64().unwrap();
     let length=if mode=="css"{css}else{len};
     let distance=length/2f64.sqrt();
     if distance>=16. {continue;}
     let (left,top)=match mode{
        "full"=>(324,7),
        "pos"=>(x%512,y%32),
        _=>(0,0)
     };
     let mut p=Pixmap::new(left+side,top+side).unwrap();
     let mut brush=strokes::Brush::new(&mut p,None,Transform::from_row(s,0.,0.,s,left as f32,top as f32),Color::from_rgba8(48,209,88,255),(0,0));
     brush.check(distance);
     let mut count=0;let mut error=0;let mut peak=0;let mut pts=vec![];
     for v in 0..side{
        for u in 0..side{
           let a=p.pixel(left+u,top+v).unwrap();let b=reference.pixel(x+u,y+v).unwrap();
           let c=[a.red(),a.green(),a.blue()];
           let d=[b.red(),b.green(),b.blue()];
           if c!=d{
              count+=1;
              for (m,n) in c.iter().zip(d){let e=m.abs_diff(n)as usize;error+=e;peak=peak.max(e)}
              if count<8{pts.push(json!([u,v,c,d]));}
           }
        }
     }
     all.push(json!({"ms":ms,"size":side,"n":count,"e":error,"peak":peak,"length":len,"css":css,"points":pts}));
  }
  let out=fs::File::create_new(dir.join(format!("{}.json",&args[2]))).unwrap();
  serde_json::to_writer(out,&all).unwrap();
}
