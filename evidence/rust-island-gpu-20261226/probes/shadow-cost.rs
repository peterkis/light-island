// Compare the old and proposed shadow math on independent synthetic window sizes.
#[path="../temp/shadow-cost/old.rs"] mod old;
#[path="../temp/shadow-cost/new.rs"] mod new;
use std::{hint::black_box,time::Instant};
type Input=(usize,usize,f64,f64,f64,f64,f64,f64);
fn render(pixels:&mut[u32],q:Input,alternate:bool){
  let (canvas_width,canvas_height,scale,width,height,radius,top,alpha)=q;
  if alternate {
    new::render(pixels,&new::ShadowSpec{canvas_width,canvas_height,scale,width,height,radius,top,alpha}).unwrap();
  }else{
    old::render(pixels,&old::ShadowSpec{canvas_width,canvas_height,scale,width,height,radius,top,alpha}).unwrap();
  }
}
fn main(){
  let mut cases=0u64;let mut pixels=0u64;
  let mut seed=43896353u64;
  let mut gen=||{seed=seed.wrapping_mul(1664525).wrapping_add(1013904223);((seed>>32)as u32)as f64/u32::MAX as f64};
  for scale in [1.,1.25,1.5,1.75,2.,2.25] {
    for i in 0..64{
      let width=32.+gen()*620.;let height=30.+gen()*460.;
      let r=width.min(height)*gen()*0.5;
      let w=((width+96.)*scale)as usize+(i%2);
      let h=((height+64.)*scale)as usize;
      let q=(w,h,scale,width,height,r,gen()*16.,gen());
      let(mut a,mut b)=(vec![u32::MAX;w*h],vec![u32::MAX;w*h]);
      render(&mut a,q,false);render(&mut b,q,true);
      if let Some(n)=a.iter().zip(&b).position(|(a,b)|a!=b){
        panic!("unequal {:?} {} {} {}",q,n,a[n],b[n]);
      }
      cases+=1;pixels+=(w*h)as u64;
    }
  }
  println!("identical {} cases, {} pixels",cases,pixels);
  for scale in [1.,1.5,2.] {
     let w=(768.*scale)as usize+96;let h=(900.*scale)as usize+48;
     let mut p=vec![0u32;w*h];
     for b in 0..4{
        let mut result=[0.;2];
        for j in 0..2{
           let id=(b+j)%2;
           let t=Instant::now();
           for i in 0..36{
              let x=(i as f64+1.)/36.;
              let q=(w,h,scale,124.+250.*x,32.+136.*x,16.+24.*x,3.25,0.9375*x);
              render(black_box(&mut p),q,id==1);
              black_box(&p);
           }
           result[id]=t.elapsed().as_secs_f64()*1000./36.;
        }
        println!("{scale} {b} {:.6} {:.6}",result[0],result[1]);
     }
  }
}
