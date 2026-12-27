// Private measurement copy only. Collect anonymous offsets, never content, and write after the UI exits.
use std::{cell::RefCell,time::Instant};
#[derive(Default)]
struct Log {
    start:Option<Instant>,last:Option<Instant>,slots:[u64;14],rows:Vec<Vec<u64>>,cost:[u64;12],counts:[u64;12]
}
impl Log {
    fn sample(&mut self,n:usize) {
        let now=Instant::now();
        if n==0 {
            self.start.get_or_insert(now);
            self.slots=[0;14];self.cost.fill(0);self.counts.fill(0);
            self.slots[0]=now.duration_since(self.start.unwrap()).as_micros()as u64;
        } else if let Some(last)=self.last {
            self.slots[n]=now.duration_since(last).as_nanos() as u64;
        }
        self.last=Some(now);
    }
    fn store(&mut self,env:&crate::window::Env,frame:&crate::window::Frame) {
        self.sample(13);
        let mut row=[0;19];row[0..14].copy_from_slice(&self.slots);
        row[14]=u64::from(frame.expanded);
        row[15]=frame.shadow.as_ref().map_or(0,|q|(q.width*10.).round() as u64);
        row[16]=frame.next_ms.map_or(0,|q|(q*1000.).round() as u64);
        row[17]=env.refresh_hz.into();row[18]=u64::from(env.gpu);
        self.rows.push([row.as_slice(),&self.cost,&self.counts].concat());
    }
}
thread_local!{static LOG: RefCell<Log> = RefCell::new(Log::default());}
pub fn mark(n:usize) { LOG.with_borrow_mut(|m|m.sample(n)) }
pub fn frame(env:&crate::window::Env,frame:&crate::window::Frame) { LOG.with_borrow_mut(|m|m.store(env,frame)) }
pub fn save() {
 let path=std::path::PathBuf::from(std::env::var_os("TIMINGS").expect("timing directory")).join("ns.json");
 LOG.with_borrow(|m|serde_json::to_writer(std::fs::File::create_new(path).unwrap(),&m.rows).unwrap());
}
pub struct Cost(Instant,usize);
pub fn begin(n:usize)->Cost {Cost(Instant::now(),n)}
impl Drop for Cost {
 fn drop(&mut self){
    let dt=self.0.elapsed().as_nanos() as u64;
    LOG.with_borrow_mut(|m|{m.cost[self.1]+=dt;m.counts[self.1]+=1});
 }
}
