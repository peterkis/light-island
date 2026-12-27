// Compare hardware and software artifacts on a complete, fixed timeline.
// This also accepts the direct --render-parity diagnostic tree.
const fs=require("fs"),path=require("path"),crypto=require("crypto"),assert=require("node:assert/strict");
const [before,after,name]=process.argv.slice(2);
assert.ok([before,after,name].every(s=>s&&/^[0-9a-zA-Z-]+$/.test(s)));
const task=path.join(__dirname,".."),root=path.join(task,"parity");
const folder=tag=>tag.startsWith('run-')?path.join(root,"temp",tag):path.join(task,'temp',tag);
const read=f=>JSON.parse(fs.readFileSync(f));
const hash=bytes=>crypto.createHash("sha256").update(bytes).digest("hex");
const capture=read(path.join(root,"capture.json"));
let report={before,after,capture:hash(fs.readFileSync(path.join(root,"capture.json"))),frames:0,different:0,hardwareFrames:0,panels:0,filters:0,tracks:[]};
for(let {name:t,frames,reference} of capture.tracks){
  let a=path.join(folder(before),t),b=path.join(folder(after),t);
  const poses=read(path.join(a,'geometry.json'));
  const against=read(path.join(b,'geometry.json'));
  const output=read(path.join(b,'renderer.json'));
  assert.equal(output.renderer,'gpu');assert.ok(output.adapter);assert.equal(output.frames,frames);
  assert.equal(poses.length,frames);
  assert.deepEqual(poses,against);
  const dif=[],buffer=[];
  for(const f of poses) {
     const left=fs.readFileSync(path.join(a,f.id+'.png'));
     const right=fs.readFileSync(path.join(b,f.id+'.png'));
     if(!left.equals(right))dif.push(f.id);
     buffer.push(hash(right));
  }
  report.tracks.push({name:t,frames,reference,output,geometryEqual:true,dif,sha256:hash(buffer.join(''))});
  report.different+=dif.length;
  report.frames+=frames;report.hardwareFrames+=output.frames;
  report.panels+=output.panels;report.filters+=output.filters;
}
assert.equal(report.frames,2354);assert.ok(report.filters>0);
report.status=report.different?'RED':'PASS';
fs.writeFileSync(path.join(task,name+'.json'),JSON.stringify(report,null,2)+'\n',{flag:'wx'});
console.log(report.status,{frames:report.frames,different:report.different,filters:report.filters,panels:report.panels});
if(report.different)process.exitCode=1;
