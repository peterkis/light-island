import {createHash} from 'node:crypto';
import {execFile} from 'node:child_process';
import {promisify} from 'node:util';
import {mkdirSync,readFileSync,writeFileSync} from 'node:fs';
import {basename,join} from 'node:path';
import assert from 'node:assert/strict';
import {createRequire} from 'node:module';

// Use the same PNG decoder shipped with the version pinned by package-lock.
const {PNG} = createRequire(import.meta.url)('playwright-core/lib/utilsBundle');
const hash = bytes => createHash('sha256').update(bytes).digest('hex');
const load = file => JSON.parse(readFileSync(file,'utf8'));
const save = (file,value) => writeFileSync(file,JSON.stringify(value,null,2)+'\n');

/** Compare *every* unpremultiplied RGBA byte, including partial coverage. */
export function difference(left,right,heat) {
  const {width,height,data:a} = left, {data:b} = right;
  assert.equal(right.width,width);
  assert.equal(right.height,height);
  assert.equal(a.length,4*width*height);
  assert.equal(b.length,a.length);
  let visible = 0, changed = 0, alpha = 0, rgb = 0, maxDelta = 0, absoluteError = 0;
  let xmin=width, ymin=height, xmax=-1, ymax=-1;
  for (let i=0;i<a.length;i+=4) {
    if (a[i+3] || b[i+3]) visible++;
    if (a[i]===b[i] && a[i+1]===b[i+1] && a[i+2]===b[i+2] && a[i+3]===b[i+3]) continue;
    changed++;
    const dr=Math.abs(a[i]-b[i]), dg=Math.abs(a[i+1]-b[i+1]);
    const db=Math.abs(a[i+2]-b[i+2]), da=Math.abs(a[i+3]-b[i+3]);
    if (da) alpha++;
    if (dr || dg || db) rgb++;
    const delta = Math.max(dr,dg,db,da);
    absoluteError += dr+dg+db+da;
    maxDelta = Math.max(maxDelta,delta);
    const x = (i/4)%width, y = Math.floor(i/(width*4));
    xmin=Math.min(xmin,x); ymin=Math.min(ymin,y);
    xmax=Math.max(xmax,x); ymax=Math.max(ymax,y);
    if (heat) {
      // Cyan indicates alpha changes. Magenta indicates RGB changes.
      // At least 72/255 coverage so even a one-byte error remains visible.
      heat.data[i]=dr||dg||db?255:0;
      heat.data[i+1]=da?255:0;
      heat.data[i+2]=255;
      heat.data[i+3]=Math.min(255,72+delta*3);
    }
  }
  return {changed,visible,alpha,rgb,maxDelta,absoluteError,bounds:changed?[xmin,ymin,xmax,ymax]:null};
}

function totals(rows) {
  const sum = key => rows.reduce((n,r)=>n+r[key],0);
  const motionMismatches = {};
  for(const r of rows) for(const key of r.motionDifferences) {
    motionMismatches[key]=(motionMismatches[key]??0)+1;
  }
  return {
    frames:rows.length,exact:rows.filter(r=>!r.changed).length,
    changed:sum('changed'),alpha:sum('alpha'),rgb:sum('rgb'),visible:sum('visible'),
    maxDelta:Math.max(...rows.map(r=>r.maxDelta)),absoluteError:sum('absoluteError'),
    sizeMismatches:rows.filter(r=>r.widthError || r.heightError).length,
    maxWidthError:Math.max(...rows.map(r=>Math.abs(r.widthError))),
    maxHeightError:Math.max(...rows.map(r=>Math.abs(r.heightError))),
    motionMismatches,
  };
}

// Measurements are diagnostic only. They never enter the Rust renderer or
// replace the exact RGBA comparisons. Match the DOM's four decimal places.
function motionDifferences(ref,f) {
  const {neck,satellite,top}=f.shape;
  const fields={
    velocityX:[ref.velocityX,f.velocity_x],velocityY:[ref.velocityY,f.velocity_y],
    opacity:[ref.opacity,f.content.opacity],scale:[ref.scale,f.content.scale],y:[ref.y,f.content.y],
    hostOpacity:[ref.effects.hostOpacity,f.opacity],top:[ref.top,top],
    neck:[ref.neck,neck && satellite>.02 && satellite<.98],reduced:[ref.reduced,f.reduced],
    presented:[ref.presented,f.surface==='lab-alert'?'alert':f.surface],
  };
  const round=x=>typeof x==='number'?Number(x.toFixed(4)):x;
  return Object.keys(fields).filter(k=>round(fields[k][0])!==round(fields[k][1]));
}

// Repeated stills may have identical PNG bytes. Reuse their decoded buffers,
// but always compare every pixel of the two timelines.
function lastDecoder() {
  let bytes, image;
  return next => {
    if (!bytes?.equals(next)) {
      image=PNG.sync.read(next);
      bytes=next;
    }
    return image;
  };
}

function strip(a,b) {
  const heat = new PNG({width:a.width,height:a.height});
  difference(a,b,heat);
  // Remove only empty margins for the presentation image. The original
  // captures and byte comparisons always use the full viewport.
  let x0=a.width,x1=0,y1=0;
  for (let i=0;i<a.data.length;i+=4) {
    if (!(a.data[i+3] || b.data[i+3] || heat.data[i+3])) continue;
    const x=i/4%a.width;
    x0=Math.min(x0,x);x1=Math.max(x1,x+1);y1=Math.max(y1,Math.floor(i/(a.width*4))+1);
  }
  const w=Math.max(1,x1-x0),h=Math.max(1,y1);
  const image = new PNG({width:3*(w+16),height:h+12});
  for (const [col,source] of [a,b,heat].entries()) {
    for(let y=0;y<image.height;y++) for(let x=0;x<w+16;x++) {
      const i=(y*image.width+col*(w+16)+x)*4;
      const j=((y-4)*a.width+x0+x-8)*4;
      const alpha=x>=8 && x<w+8 && y>=4 && y<h+4 ? source.data[j+3]/255 : 0;
      const bg=col===2 ? 24 : 205;
      for(let k=0;k<3;k++) image.data[i+k]=alpha?Math.round(bg*(1-alpha)+alpha*source.data[j+k]):bg;
      image.data[i+3]=255;
    }
  }
  return image;
}

async function renderTrack(path,exe,run,track) {
  const {name} = track;
  assert.match(name,/^[a-z0-9-]+$/);
  const source=join(path,'temp',name),output=join(path,'temp',run,name);
  const timeline=join(source,'timeline.json');
  assert.equal(hash(readFileSync(timeline)),track.timeline,'timeline changed');
  const browser=load(join(source,'browser.json'));
  assert.equal(hash(browser.map(x=>x.sha256).join('')),track.reference,'browser capture changed');
  mkdirSync(output,{recursive:true});
  await promisify(execFile)(exe,['--render-parity',timeline,output],{windowsHide:true,timeout:300000});
  let renderer;
  if(process.env.SAMEWAVE_PARITY_RENDERER){
    renderer=load(join(output,'renderer.json'));
    assert.equal(renderer.renderer,process.env.SAMEWAVE_PARITY_RENDERER);
    assert.equal(renderer.effects,process.env.SAMEWAVE_PARITY_EFFECTS ?? 'standard');
    assert.equal(renderer.frames,track.frames);
    if(renderer.renderer==='gpu'){
      assert.equal(renderer.engine,'gpui_renderer_d3d11');
      assert.ok(renderer.adapter?.length>0);
      assert.ok(renderer.gpuiFrames>0 && renderer.gpuiFrames<=track.frames);
      assert.ok(renderer.filters>=0 && renderer.filters<=renderer.panels);
      assert.ok(renderer.panels<=track.frames);
    }
  }
  return {source,output,browser,renderer};
}

function compareTrack({source,output,browser,renderer},track,viewport) {
  const {name}=track;
  const geometry=load(join(output,'geometry.json'));
  assert.ok(track.frames>0);
  assert.equal(geometry.length,track.frames);
  assert.equal(browser.length,track.frames);
  const hashes=[],rows=[];
  const referenceImage=lastDecoder(),candidateImage=lastDecoder();
  for(const [i,frame] of browser.entries()) {
    const {id,now,width,height}=frame;
    assert.match(id,/^[a-z0-9-]+$/);
    const actual=geometry[i];
    assert.equal(actual.id,id);
    const reference=readFileSync(join(source,'reference',id+'.png'));
    assert.equal(hash(reference),frame.sha256,id+' reference modified');
    const bytes=readFileSync(join(output,id+'.png'));
    hashes.push(hash(bytes));
    const a=referenceImage(reference),b=candidateImage(bytes);
    assert.equal(a.width,viewport.width);assert.equal(a.height,viewport.height);
    const diff=difference(a,b);
    // data-current-width/height are emitted to four decimals by the original.
    const error=(x,y)=>Number((Number(x.toFixed(4))-y).toFixed(4));
    const widthError=error(actual.width,width),heightError=error(actual.height,height);
    rows.push({id,now,...diff,widthError,heightError,motionDifferences:motionDifferences(frame,actual.frame)});
  }
  const steps=track.steps.map(({name:label,id})=>{
    const samples=rows.filter(row=>row.id.slice(5)===label);
    assert.equal(samples.at(-1)?.id,id);
    const worst=samples.reduce((a,b)=>a.changed>b.changed?a:b);
    for(const sample of new Set([id,worst.id])) {
      const a=PNG.sync.read(readFileSync(join(source,'reference',sample+'.png')));
      const b=PNG.sync.read(readFileSync(join(output,sample+'.png')));
      writeFileSync(join(output,sample+'-comparison.png'),PNG.sync.write(strip(a,b)));
    }
    return {label,...totals(samples),worst:worst.id,last:id,lastChanged:samples.at(-1).changed};
  });
  save(join(output,'pixels.json'),rows);
  return {rows,summary:{name,sha256:hash(hashes.join('')),renderer,...totals(rows),steps}};
}

export async function compare(path,exe,names) {
  const capture=load(join(path,'capture.json'));
  const run='run-'+new Date().toISOString().replace(/[:.]/g,'-');
  const rows=[],tracks=[];
  const sha256=hash(readFileSync(exe));
  const selection=(names.length? names : capture.tracks.map(x=>x.name)).map(name=>{
    const track=capture.tracks.find(t=>t.name===name);
    assert.ok(track,'Missing capture '+name);
    return track;
  });
  assert.ok(selection.length>0);
  assert.equal(new Set(selection).size,selection.length);
  // At most one renderer. Compare the last completed sequence while the
  // next is drawing. Always reap the owned process, even on a bad PNG.
  let pending=renderTrack(path,exe,run,selection[0]);
  try {
    for(const [i,track] of selection.entries()) {
      const rendered=await pending;
      const next=selection[i+1];
      pending=next ? renderTrack(path,exe,run,next) : null;
      const result=compareTrack(rendered,track,capture.viewport);
      rows.push(...result.rows);
      tracks.push(result.summary);
      console.log(track.name,totals(result.rows));
    }
  } finally {
    await pending;
  }
  assert.equal(hash(readFileSync(exe)),sha256,'renderer changed during comparison');
  assert.ok(rows.length>0);
  const summary=totals(rows);
  const status=summary.changed===0 && summary.sizeMismatches===0 && !Object.keys(summary.motionMismatches).length ? 'PASS':'RED';
  const file=join(path,run+'.json');
  save(file,{status,run,exe:basename(exe),sha256,summary,tracks});
  console.log(status,file,summary);
  if (status==='RED') process.exitCode=1;
}
