#![allow(dead_code)]
mod strokes;
use std::io::{self, BufRead, Write};
use tiny_skia::{Color,Pixmap,PathBuilder,Transform};
fn main() {
 let mut out=io::BufWriter::new(io::stdout());
 for text in io::stdin().lock().lines() {
  let nums=text.unwrap().split_whitespace().map(|v| v.parse::<f32>().unwrap()).collect::<Vec<_>>();
  let (x,y,side,w,ink,bg)=(nums[0] as i32,nums[1] as i32,nums[2] as u32,nums[3],nums[4] as u8,nums[5] as i32);
  let mut pix=Pixmap::new(side,side).unwrap();
  if bg>=0 { pix.fill(Color::from_rgba8(bg as u8,bg as u8,bg as u8,255)); }
  let tx=(side as f32-12.)*0.5;
  let mut path=PathBuilder::new();
  for s in nums[6..].chunks_exact(4) {
   path.move_to(s[0]*2.,s[1]*2.);
   path.line_to(s[2]*2.,s[3]*2.);
  }
  let tr=Transform::from_row(0.5,0.,0.,0.5,tx,tx);
  let color=Color::from_rgba8(ink,ink,ink,255);
  #[cfg(before)]
  let mut brush=strokes::Brush::new(&mut pix,None,tr,color);
  #[cfg(not(before))]
  let mut brush=strokes::Brush::new(&mut pix,None,tr,color,(x-tx as i32,y-tx as i32));
  brush.icon(&path.finish().unwrap(),2.*w as f64);
  for p in pix.pixels(){
   assert_eq!(p.red(),p.green());
   assert_eq!(p.green(),p.blue());
   if bg>=0 {assert_eq!(p.alpha(),255);}
   out.write_all(&[if bg>=0 {p.red()} else {p.alpha()}]).unwrap();
  }
 }
}
