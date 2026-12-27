mod icon_atlas; mod blur; mod content; mod motion; mod state; mod draw; mod parity; mod scene; mod silhouette; mod typeface;
pub mod window {
 #[derive(Default)]
 pub struct Env {pub width:u32,pub height:u32,pub scale:f64,pub available:f64,pub available_height:f64,pub now:f64,pub dark:bool,pub notification:i32}
 impl Env {pub fn frame_ms(&self)->f64 {16.}}
 #[derive(Default)]
 pub struct Frame {pub pixmap:Option<tiny_skia::Pixmap>,pub polygons:Vec<Vec<[f64;2]>>,pub shadow:Option<Shadow>,pub expanded:bool,pub sample:bool,pub next_ms:Option<f64>}
 pub struct Shadow {pub width:f64,pub height:f64,pub radius:f64,pub top:f64,pub alpha:f64,pub shift:f64}
}
fn main()->Result<(),Box<dyn std::error::Error>>{
 typeface::initialize()?;
 let args:Vec<_>=std::env::args().skip(1).map(std::path::PathBuf::from).collect();
 parity::render(&args[0],&args[1])
}
mod strokes;
