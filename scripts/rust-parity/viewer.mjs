import {readFileSync,writeFileSync} from 'node:fs';
import {join} from 'node:path';
import assert from 'node:assert/strict';
import {isDisposal,splitScope} from './scope.mjs';

const load = path => JSON.parse(readFileSync(path,'utf8'));

// Embed only frame metadata. All image paths remain relative to the local
// evidence directory. No server, remote requests or file:// fetch required.
export function viewer(path,run) {
  assert.match(run,/^run-[\dTZ-]+$/);
  const result=load(join(path,run+'.json'));
  const root=join(path,'temp',run);
  const tracks=result.tracks.map(({name,steps})=>{
    assert.match(name,/^[a-z0-9-]+$/);
    const browser=load(join(path,'temp',name,'browser.json'));
    const geometry=load(join(root,name,'geometry.json'));
    const pixels=load(join(root,name,'pixels.json'));
    const frames=pixels.map(({id,now,changed,alpha,rgb,maxDelta},i)=>{
      assert.equal(browser[i].id,id);
      assert.equal(geometry[i].id,id);
      const {width,height,mode}=browser[i];
      const w=+geometry[i].width.toFixed(4),h=+geometry[i].height.toFixed(4);
      return {id,now,changed,alpha,rgb,maxDelta,width,height,w,h,mode};
    });
    const height=Math.max(176,Math.ceil(Math.max(...frames.map(f=>Math.max(f.h,f.height))))+24);
    return {name,steps:steps.map(s=>({...s,accepted:isDisposal(name,s.label)})),height,frames};
  });
  const {required,accepted}=splitScope(result);
  const data={tracks,summary:result.summary,required,accepted,sha:result.sha256};
  const html=readFileSync(new URL('./viewer.html',import.meta.url),'utf8');
  const output=join(root,'viewer.html');
  writeFileSync(output,html.replace('/*DATA*/null',()=>JSON.stringify(data).replaceAll('<','\\u003c')),{flag:'wx'});
  console.log(output);
}
