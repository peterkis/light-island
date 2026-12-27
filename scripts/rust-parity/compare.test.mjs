import assert from 'node:assert/strict';
import test from 'node:test';
import {difference} from './compare.mjs';

function image(...bytes) {
  return {width:2,height:2,data:Buffer.from(bytes)};
}

test('exact frames require equality of all four channels at every coordinate',()=>{
  const a=image(0,0,0,0, 1,2,3,255, 0,0,0,0, 0,0,0,0);
  const b=image(1,0,0,0, 1,2,3,254, 0,0,0,0, 0,255,1,1);
  const heat=image(...Buffer.alloc(16));
  assert.deepEqual(difference(a,b,heat),{
    visible:2,changed:3,rgb:2,alpha:2,maxDelta:255,absoluteError:259,bounds:[0,0,1,1],
  });
  assert.ok(heat.data[3]>0);
  assert.equal(heat.data[11],0);
  assert.equal(difference(a,a).changed,0);
  assert.throws(()=>difference(a,{...b,width:3}));
});
