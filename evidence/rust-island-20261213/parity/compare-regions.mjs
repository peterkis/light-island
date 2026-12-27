// Inspect two runs of the same capture. Coordinates originate in Chrome's
// viewport, independently of either candidate. All endpoints are inclusive.
import {readFileSync,writeFileSync} from 'node:fs';
import {join} from 'node:path';
import {createRequire} from 'node:module';
import {createHash} from 'node:crypto';
import assert from 'node:assert/strict';
import {difference} from '../../../scripts/rust-parity/compare.mjs';
const {PNG}=createRequire(import.meta.url)('playwright-core/lib/utilsBundle');
const [path,before,after,option]=process.argv.slice(2);
const load=file=>JSON.parse(readFileSync(file,'utf8'));
const hash=bytes=>createHash('sha256').update(bytes).digest('hex');
for (const id of [before,after]) assert.match(id,/^run-[\dTZ-]+$/);
const report={
  before,after,coordinates:'inclusive [x0,y0,x1,y1], original physical pixels, no scaling',
  metric:'sum of absolute RGBA byte errors, zero tolerance',
  frames:[],
};

function metrics(a,b,bounds) {
  const total={pixels:0,changed:0,alpha:0,rgb:0,absoluteError:0,maxDelta:0};
  for (const [x0,y0,x1,y1] of bounds) {
    const width=x1-x0+1,height=y1-y0+1;
    const [left,right]=[a,b].map(image=>{
      assert.ok(x0>=0 && y0>=0 && x1<image.width && y1<image.height);
      const out=new PNG({width,height});
      PNG.bitblt(image,out,x0,y0,width,height,0,0);
      return out;
    });
    const d=difference(left,right);
    total.pixels+=width*height;
    for(const k of ['changed','alpha','rgb','absoluteError']) total[k]+=d[k];
    total.maxDelta=Math.max(total.maxDelta,d.maxDelta);
  }
  total.mae=total.absoluteError/(4*total.pixels);
  return total;
}

const roll=option==='--roll';
const samples=roll
  ? load(join(path,'temp','timer','browser.json')).filter(f=>f.id.endsWith('-roll')).map(f=>['timer',f.id])
  : [['timer','0061-expand'],['lab','0313-read']];
for (const [track,id] of samples) {
  assert.match(id,/^[a-z0-9-]+$/);
  const frames=load(join(path,'temp',track,'browser.json'));
  const ref=frames.find(f=>f.id===id);
  assert.ok(ref);
  const frame={
    track,id,sha256:{},regions:[],
  };
  const [source,a,b]=['reference',before,after].map(run=>{
    const file=run==='reference'?join(path,'temp',track,'reference',id+'.png'):join(path,'temp',run,track,id+'.png');
    const bytes=readFileSync(file);
    frame.sha256[run]=hash(bytes);
    return PNG.sync.read(bytes);
  });
  assert.equal(frame.sha256.reference,ref.sha256);
  const regions=track==='timer'?{timerDigits:[[282,45,366,85]]}:{labCardArea:[[200,124,567,517]]};
  if (track==='lab') {
    // First four complete text rows and the visible part of the fifth. Keep
    // the colored range bars, rounded card edges and section heading out.
    const names=ref.boxes.filter(b=>b.class==='lab-name');
    const references=ref.boxes.filter(b=>b.class==='lab-reference');
    const visible=names.filter(b=>b.y<518);
    assert.equal(visible.length,5);
    regions.labTextRows=visible.map((b,i)=>[
      214,Math.floor(b.y),553,Math.min(517,Math.ceil(references[i].y+references[i].height)-1),
    ]);
  }
  for (const [name,bounds] of Object.entries(regions)) {
    const previous=metrics(source,a,bounds),current=metrics(source,b,bounds);
    const change=current.absoluteError-previous.absoluteError;
    const changePercent=previous.absoluteError?100*change/previous.absoluteError:null;
    frame.regions.push({name,bounds,previous,current,change,changePercent});
    console.log(id,name,previous.absoluteError,current.absoluteError,changePercent===null?'n/a':changePercent+'%');
  }
  report.frames.push(frame);
}
if (roll) {
  assert.equal(samples.length,16);
  const sum=key=>report.frames.reduce((total,f)=>total+f.regions[0][key].absoluteError,0);
  report.sum={previous:sum('previous'),current:sum('current')};
}
writeFileSync(join(path,after+(roll?'-roll':'-regions')+'.json'),JSON.stringify(report,null,2)+'\n',{flag:'wx'});
