import assert from 'node:assert/strict';
import test from 'node:test';
import {splitScope} from './scope.mjs';

const step=(label,changed=0)=>({
  label,frames:1,exact:Number(!changed),visible:1,changed,alpha:0,rgb:changed,
  maxDelta:changed,absoluteError:changed,
});
const empty={sizeMismatches:0,motionMismatches:{}};
function example() {
  return {
    tracks:[
      {name:'lab',steps:[step('read'),step('burn',1),step('done')]},
      {name:'reduced',steps:[step('burn',1),step('done')]},
    ],
    summary:{...empty,frames:5,exact:3,visible:5,changed:2,alpha:0,rgb:2,maxDelta:1,absoluteError:2},
  };
}

test('only the two report disposal effects accept pixel differences',()=>{
  const input=example();
  const result=splitScope(input);
  assert.equal(result.status,'PASS');
  assert.equal(result.required.frames,3);
  assert.equal(result.required.changed,0);
  assert.equal(result.accepted.changed,2);
  assert.equal(input.summary.changed,2);
  for(const label of ['read','mask','reveal','done','burn-out','collapse']) {
    const source=example();
    source.tracks[0].steps[1].label=label;
    assert.equal(splitScope(source).status,'RED',label);
  }
  input.tracks[1].name='timer';
  assert.equal(splitScope(input).status,'RED');
});

test('size and motion errors stay blocking even on a disposal-only track',()=>{
  const input=example();
  input.summary.sizeMismatches=1;
  assert.equal(splitScope(input).status,'RED');
  input.summary.sizeMismatches=0;
  input.summary.motionMismatches={scale:1};
  assert.equal(splitScope(input).status,'RED');
  const burn=step('burn');
  assert.equal(splitScope({tracks:[{name:'lab',steps:[burn]}],summary:{...burn,...empty}}).status,'RED');
});

test('unclassified and double-counted frames fail reconciliation',()=>{
  for(const count of [4,6]) {
    const input=example();
    input.summary.frames=count;
    assert.throws(()=>splitScope(input),/frames/);
  }
});
