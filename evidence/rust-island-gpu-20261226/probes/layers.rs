#![allow(dead_code)]
use std::{fs,path::Path};
use serde_json::{Value,json};
use tiny_skia::{Pixmap,IntSize};
mod blur;
mod draw;
fn decode(path:&Path) ->Vec<u8>{
 let mut reader=png::Decoder::new(fs::File::open(path).unwrap()).read_info().unwrap();
 let mut data=vec![0;reader.output_buffer_size()];
 let info=reader.next_frame(&mut data).unwrap();
 assert_eq!(info.color_type,png::ColorType::Rgba);
 data
}
struct Layer {
   m:Value,raw:Pixmap,mask:Vec<u8>,reference:Vec<u8>,w:usize,h:usize,alpha:f64,
   css:f64,sigma:f64,center:(f64,f64),
}
impl Layer{
 fn from_file(path:&Path,dir:&Path)->Self{
   let data=fs::read(path).unwrap();
   let len=u32::from_le_bytes(data[..4].try_into().unwrap()) as usize;
   let meta:Value=serde_json::from_slice(&data[4..4+len]).unwrap();
   let s=|k:&str|meta[k].as_f64().unwrap();
   let (w,h)=(s("w") as usize,s("h") as usize);
   let mut mask=data[4+len..4+len+w*h].to_vec();
   let raw=Pixmap::from_vec(data[4+len+w*h..].to_vec(),IntSize::from_wh(w as u32,h as u32).unwrap()).unwrap();
   let target=decode(&dir.join(format!("{}.png",meta["id"].as_str().unwrap())));
   let (left,top)=(s("x") as i32,s("y") as i32);
   let mut reference=vec![0u8;w*h*4];
   for (i,amount) in mask.iter_mut().enumerate(){
      if *amount==0 {continue}
      let (x,y)=((i%w)as i32+left,(i/w)as i32+top);
      let p=(4*(y*768+x)) as usize;
      if target[p+3]!=255{*amount=0;continue}
      reference[i*4..i*4+4].copy_from_slice(&target[p..p+4]);
   }
   let alpha=s("alpha");let sigma=s("sigma");let css=(s("opacity")*1e4).round()/1e4;
   let center=(meta["center"][0].as_f64().unwrap(),meta["center"][1].as_f64().unwrap());
   Self{m:meta,w,h,alpha,sigma,css,center,raw,mask,reference}
 }
 fn filtered(&self,fade:f64)->(Pixmap,f64){
    let mut p=self.raw.clone();
    let folded=blur::blur_and_fade(&mut p,self.sigma,self.center,fade);
    if !folded{blur::gaussian(&mut p,self.sigma);}
    (p,if folded{1.}else{fade})
 }
 fn score(&self,p:&Pixmap,alpha:f64,unorm:bool)->[u32;4] {
    let lut:[u8;256]=std::array::from_fn(|i|{
      if unorm{draw::quantize_channel(i as f64*alpha)}
      else{((i as f32*(1./255.))*(alpha as f32)*255.).round_ties_even() as u8}
    });
    let data=p.data();
    let mut n=[0u32;4];
    for (i,&pixel) in self.mask.iter().enumerate(){
      if pixel==0 {continue}
      let k=i*4;
      let mut e=0;
      for j in k..k+3 {e+=u32::from(self.reference[j].abs_diff(lut[data[j] as usize]));}
      if e>0 {n[0]+=1;n[1]+=e;n[2]+=u32::from(e>3);n[3]=n[3].max(e)}
    }
    n
 }
 fn compare(&self)->Vec<[u32;4]> {
    let mut result=Vec::new();
    for fade in [self.alpha,self.css,(self.css*255.).floor()/255.,(self.css*255.).ceil()/255.] {
       let (p,a)=self.filtered(fade);
       result.push(self.score(&p,a,false)); result.push(self.score(&p,a,true));
    }
    result
 }
}
fn main(){
 let source=std::env::args().nth(1).unwrap();
 let tgt=std::env::args().nth(2).unwrap();
 let mut rows=Vec::new();
 for name in ["activity","timer","stack","dock","reverse","swipe","lab","reduced"]{
  let folder=Path::new(&source).join(name);
  for path in fs::read_dir(&folder).unwrap(){
    let path=path.unwrap().path();
    if !path.to_str().unwrap().ends_with(".layer") || path.to_str().unwrap().ends_with("burn.layer"){continue}
    let l=Layer::from_file(&path,&Path::new(&tgt).join(name).join("reference"));
    let phase=if l.sigma<0.25{"small"}else if l.sigma<=2./3. {"compact"}else if l.sigma<=4.{"separate"}else{"wide"};
    rows.push(json!({"m":l.m,"phase":phase,"track":name,"values":l.compare()}));
  }
 }
 println!("{}",serde_json::to_string(&rows).unwrap());
}
