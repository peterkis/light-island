// Drive the actual Rust gesture state, spring, DIPs and GPUI readback.
// Inputs are synthetic state + pointer positions. No expected pixels are used.
const fs = require('node:fs'), path = require('node:path'), cp = require('node:child_process');
const assert = require('node:assert/strict'), crypto = require('node:crypto');
const {PNG} = require('playwright-core/lib/utilsBundle');
const folder = path.resolve(__dirname, '..');
const [exe, tag, effect='standard', scaleText='1', kind='pair', extra=''] = process.argv.slice(2);
const shadows=extra==='shadows';
assert.match(tag, /^[\w-]+$/);
const scale = Number(scaleText);
const base = path.join(folder, 'temp', 'tether',tag);
const output = path.join(folder,'tether',tag+'.json');
assert.ok(!fs.existsSync(base) && !fs.existsSync(output),'use new evidence');
const read = p => JSON.parse(fs.readFileSync(p));
const hash = p => crypto.createHash('sha256').update(fs.readFileSync(p)).digest('hex');
const poses = read(path.join(folder,'parity/temp/activity/timeline.json')).frames;
const activity = kind === 'activity';
const solo = kind === 'solo';
const reduced = kind === 'reduced';
const width=768, height=320;
const frames=[], cues=[];
const template = structuredClone(poses[activity?210:130]);
assert.equal(template.surface,'compact');
template.state.settings.compactText=true;
template.state.settings.dock='notch';
template.satellite=!solo;
template.reduced=template.state.reduced=reduced;
template.state.settings.reduced=reduced;
if(solo) {
  template.state.queue.items=[];
  template.state.selectedActivity=null;
  template.state.selected='timer';
}
const x=solo?384:518;
let pointer = [x,18];
function go(name,count,to,action=null) {
  const start=pointer;
  cues.push({name,first:frames.length,last:frames.length+count-1});
  for(let i=1;i<=count;i++){
    const t=i/count, p=t*t*(3-2*t);
    const pt=to?to.map((n,j)=>Math.round(start[j]+(n-start[j])*p)):start;
    const now=frames.length*1000/60;
    const f=structuredClone(template);
    Object.assign(f,{id:String(frames.length).padStart(4,'0')+'-'+name,now,key:101});
    if(!activity) {
      const remaining=748500-now;
      f.state.timer={status:'running',duration:1500000,remaining,deadline:1500000};
      f.state.remaining=remaining;
    }
    if(action && i===1)f.pointer=[action,...pt];
    else if(to)f.pointer=['move',...pt];
    f.xy=pt;
    frames.push(f);
    pointer=pt;
  }
}
go('joined',12);
go('grab',5,null,'down');
go('stretch',30,[x-24,solo?55:59]);
go('neck',18);
go('tear',29,[595,214]);
go('park',35,null,'up');
go('regrab',6,null,'down');
go('near',38,[solo?395:466,solo?55:59]);
go('bridge',26);
go('merge',52,null,'up');
go('rest',13);
fs.mkdirSync(base,{recursive:true});
fs.mkdirSync(path.dirname(output),{recursive:true});
const timeline=path.join(base,'timeline.json');
fs.writeFileSync(timeline, JSON.stringify({width,height,scale,frames,interactions:true,shadows}));
const report={kind,tag,effect,scale,frames:frames.length,exe:hash(exe),timeline:hash(timeline),cues,backends:{}};
for(const renderer of ['cpu','gpu']) {
  const dir=path.join(base,renderer);
  cp.execFileSync(exe,['--render-parity',timeline,dir],{windowsHide:true,timeout:200000,stdio:'inherit',
    env:{...process.env,SAMEWAVE_PARITY_EFFECTS:effect,SAMEWAVE_PARITY_RENDERER:renderer}});
  const backend=report.backends[renderer]=read(path.join(dir,'renderer.json'));
  assert.equal(backend.renderer,renderer);
  assert.equal(backend.effects,effect);
  assert.equal(backend.shadows,shadows);
  if(renderer==='gpu') {
    assert.equal(backend.engine,'gpui_renderer_d3d11');
    assert.ok(backend.gpuiFrames>0);
  }
  assert.ok(backend.companionFrames>0);
}
const cpu=path.join(base,'cpu'),gpu=path.join(base,'gpu');
const view=read(path.join(gpu,'geometry.json'));
assert.deepEqual(view,read(path.join(cpu,'geometry.json')));
assert.equal(view.length,frames.length);
const seen=[],fail=[],proof=[];
const fp=crypto.createHash('sha256');
for(const [i,f] of view.entries()) {
  assert.equal(f.id,frames[i].id);
  const file=f.id+'.png';
  const a=path.join(cpu,file),b=path.join(gpu,file);
  const ca=hash(a),cb=hash(b);
  fp.update(cb);
  if(ca!==cb) {
    const pa=PNG.sync.read(fs.readFileSync(a)),pb=PNG.sync.read(fs.readFileSync(b));
    let n=0,m=0;
    for(let i=0;i<pa.data.length;i++)if(pa.data[i]!==pb.data[i]){
      n++;m=Math.max(m,Math.abs(pa.data[i]-pb.data[i]));
    }
    fail.push({id:f.id,bytes:n,max:m});
  }
  const value=[f.unit,f.contours.length,!!f.outboard].join('/');
  if(seen.at(-1)?.state!==value)seen.push({i,state:value});
}
for(const cue of cues) {
  const f=view[cue.last];
  proof.push({name:cue.name,pose:cue.last,unit:f.unit,contours:f.contours.length,outboard:f.outboard,host:f.frame.shape.width});
}
Object.assign(report,{proof,seen,fail,hash:fp.digest('hex'),status:'RED'});
const point=name=>view[cues.find(c=>c.name===name).last];
try {
  assert.equal(point('joined').unit,2);
  assert.equal(point('joined').contours.length,1);
  assert.equal(point('neck').unit,3);
  assert.equal(point('neck').contours.length,reduced?2:4);
  assert.equal(point('park').unit,5);
  assert.ok(point('park').outboard);
  assert.equal(point('bridge').unit,3);
  assert.equal(point('bridge').contours.length,reduced?2:4);
  assert.equal(point('rest').unit,2);
  assert.equal(point('rest').contours.length,1);
  assert.ok(Math.abs(point('rest').frame.shape.width-point('joined').frame.shape.width)<0.05);
  assert.equal(fail.length,0);
  report.status='PASS';
} finally {
  fs.writeFileSync(output,JSON.stringify(report,null,2)+'\n',{flag:'wx'});
  console.log(report.status,tag,report.frames,report.backends.gpu,seen,fail.slice(0,4));
}
