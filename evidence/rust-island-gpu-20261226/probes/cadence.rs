// Standalone timer experiment. Does not open a window or change system timer settings.
use std::{ptr::null, time::Instant};
#[path="../temp/cadence.rs"] mod cadence;
use cadence::Cadence;
#[link(name="kernel32")]
extern "system" {
 fn CreateWaitableTimerExW(attr:*const u8, name:*const u16, flags:u32, access:u32)->isize;
 fn SetWaitableTimer(handle:isize,due:*const i64,period:i32,cb:*const u8,data:*const u8,resume:i32)->i32;
 fn WaitForSingleObject(handle:isize,timeout:u32)->u32;
 fn CloseHandle(handle:isize)->i32;
}
fn main(){
 const PERIOD:f64=1000./60.;
 let timer=unsafe{CreateWaitableTimerExW(null(),null(),2,0x1f0003)};
 assert!(timer!=0);
 for i in 0..4 {
   for n in 0..2 {
    let anchored=(i+n)%2==1;
    let mut clock=Cadence::default();
    let start=Instant::now();let now=||start.elapsed().as_secs_f64()*1000.;
    let mut samples=Vec::new();
    let mut prev=now();
    for _ in 0..60 {
       let deadline=if anchored{clock.schedule(prev,PERIOD,true,Some(PERIOD))}else{prev+PERIOD};
       let wait=deadline-now();
       if wait>0.{
          let due=-((wait*10000.).ceil()as i64);
          unsafe{
             assert!(SetWaitableTimer(timer,&due,0,null(),null(),0)!=0);
             assert_eq!(WaitForSingleObject(timer,3000),0);
          }
       }
       let t=now();
       samples.push(t-prev);
       prev=t;
    }
    println!("{i} {} {:?}",if anchored{"stable"}else{"prior"},samples);
   }
 }
 unsafe{CloseHandle(timer);}
}
