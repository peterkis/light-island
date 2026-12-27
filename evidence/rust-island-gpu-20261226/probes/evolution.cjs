// Compare every accepted and required frame against a prior native release.
// Original pixels, motion checks and burn-stage classification remain unchanged.
const path=require('node:path'),fs=require('node:fs'),crypto=require('node:crypto'),assert=require('node:assert/strict');
const task=path.resolve(__dirname,'..');
const [before,after]=process.argv.slice(2);
assert.ok([before,after].every(tag=>/^gpui\d+$/.test(tag))&&before!==after);
const load=p=>JSON.parse(fs.readFileSync(path.join(task,p+'.json')));
const hash=p=>crypto.createHash('sha256').update(fs.readFileSync(path.join(task,p))).digest('hex');
const v0=load(before+'-modes'),v1=load(after+'-modes');
const stats=()=>({n:0,exact:0,beforeExact:0,improved:0,degraded:0,lowerError:0,higherError:0,unchanged:0,
  beforePixels:0,pixels:0,beforeError:0,error:0,priorExactLost:0,newExact:0});
function update(s,old,row) {
 s.n++;
 s.beforeExact+=+(old.changed===0);s.exact+=+(row.changed===0);
 s.improved+=+(row.changed<old.changed);s.degraded+=+(row.changed>old.changed);
 s.lowerError+=+(row.absoluteError<old.absoluteError);s.higherError+=+(row.absoluteError>old.absoluteError);
 s.unchanged+=+(old.changed===row.changed&&old.absoluteError===row.absoluteError);
 s.beforePixels+=old.changed;s.pixels+=row.changed;
 s.beforeError+=old.absoluteError;s.error+=row.absoluteError;
 s.priorExactLost+=+(old.changed===0&&row.changed!==0);s.newExact+=+(old.changed!==0&&row.changed===0);
}
const result={before,after,original:hash('parity/capture.json'),beforeQA:v0.qaExecutableSHA256,afterQA:v1.qaExecutableSHA256};
for(const mode of ['classic','standard']){
  const p=v0[mode],q=v1[mode],check=load('parity/'+q.run+'-scope');
  const summary=stats(),exclusion=stats(),byAction={},regressed=[],newExact=[];
  for(const {name,frames} of load('parity/capture').tracks){
    const from='parity/temp/'+p.run+'/'+name+'/',current='parity/temp/'+q.run+'/'+name+'/';
    const a=load(from+'pixels'),b=load(current+'pixels');
    assert.equal(a.length,frames);assert.equal(b.length,frames);
    assert.deepEqual(load(from+'geometry'),load(current+'geometry'),name);
    for(let i=0;i<a.length;i++){
      const ref=a[i],out=b[i];
      assert.equal(ref.id,out.id);
      const key=name+'/'+out.id.slice(5);
      if(key==='lab/burn'||key==='reduced/burn'){
        update(exclusion,ref,out);
        continue;
      }
      update(summary,ref,out);update(byAction[key]??=stats(),ref,out);
      if(ref.changed<out.changed||ref.absoluteError<out.absoluteError)regressed.push({
        name,id:out.id,before:ref.changed,after:out.changed,
        beforeAbsolute:ref.absoluteError,afterAbsolute:out.absoluteError,
        lostExact:ref.changed===0,peak:out.maxDelta
      });
      if(ref.changed>0&&!out.changed)newExact.push(name+'/'+out.id);
    }
  }
  assert.equal(summary.n,2279);assert.equal(exclusion.n,75);
  assert.equal(summary.pixels,check.required.changed);
  assert.equal(summary.exact,check.required.exact);
  assert.equal(summary.error,check.required.absoluteError);
  assert.equal(summary.exact,summary.beforeExact+summary.newExact-summary.priorExactLost);
  console.log(mode,summary);
  result[mode]={source:p.run,target:q.run,geometryEqual:true,summary,exclusion,byAction,regressed,newExact};
}
fs.writeFileSync(path.join(task,after+'-vs-'+before+'.json'),JSON.stringify(result,null,2)+'\n',{flag:'wx'});
if(result.classic.summary.priorExactLost||result.standard.summary.priorExactLost)process.exitCode=1;
