// Offline calibration for quarter-pixel edge interpolation. The only input
// is a synthetic grid of triangles, independent of all island geometry,
// reference images, motion scenarios and text. The Rust build embeds the
// resulting bit tables and requires no browser to render them.
import assert from 'node:assert/strict';
import {createHash} from 'node:crypto';
import {writeFileSync} from 'node:fs';
import {chromium} from '@playwright/test';

const [output,option,...extra]=process.argv.slice(2);
assert.ok(output && !extra.length && (!option||option==='--shared'),'Expected a new .bin file path and optionally --shared');
const gcd=(x,y)=>y?gcd(y,x%y):x;
const limit=16;  // four device pixels on a quarter-pixel grid
const header=2*limit*limit;

// A, B have the same coverage. C is across the ramp from B. Set the
// sample point to the origin. At exactly half coverage, 2B + (C-B)
// lies on the integer lattice along AB. Endpoints belong to adjacent
// triangles and are excluded here.
function triangles(){
  const samples=[];
  for(let dx=-limit;dx<=limit;dx++)for(let dy=-limit;dy<=limit;dy++){
    if(!dx || !dy)continue;
    const span=gcd(Math.abs(dx),Math.abs(dy));
    for(let nx=-4;nx<=4;nx+=2)for(let ny=-4;ny<=4;ny+=2){
      if(![8,16,20].includes(nx*nx+ny*ny) || dx*ny===dy*nx)continue;
      for(let j=1;2*j<span;j++){
        const x=dx/span*j-nx/2,y=dy/span*j-ny/2;
        const vertices=[[x-dx,y-dy],[x,y],[x+nx,y+ny]];
        for(const inside of [0,1])samples.push({vertices,inside,dx,dy,nx,ny,j});
      }
    }
  }
  assert.equal(samples.length,13056);
  return samples;
}

function encode(samples,coverage){
  const offsets=[];
  let count=0;
  for(let x=1;x<=limit;x++)for(let y=1;y<=limit;y++){
    const span=gcd(x,y);
    offsets.push(span,count);
    count+=Math.floor((span-1)/2);
  }
  const profile=Buffer.alloc(header+4*count*8);
  assert.equal(profile.length,4096);
  profile.set(offsets);
  const used=new Set();
  for(const [i,{dx,dy,nx,ny,j,inside}] of samples.entries()){
    const index=2*((Math.abs(dx)-1)*limit+Math.abs(dy)-1);
    const quadrant=Number(dx<0)*2+Number(dy<0);
    const row=(offsets[index+1]+j-1)*4+quadrant;
    const bit=2*((nx/2+2)*5+(ny/2+2))+inside;
    const addr=header+8*row+Math.floor(bit/8);
    const key=8*addr+bit%8;
    assert.ok(addr<profile.length && !used.has(key));
    used.add(key);
    assert.ok(coverage[i]===127 || coverage[i]===128,'Expected one of the two half-coverage bytes');
    if(coverage[i]===127)profile[addr]|=1<<(bit%8);
  }
  return profile;
}

// At a common edge exactly one of the two triangles owns the sample.
// Cover every orientation of a five-pixel rail, each 1-DIP (or diagonal)
// connector and either side of the band. The origin is the edge midpoint.
const range=20;
function edgeSamples(){
  const out=[];
  const directions=[];
  for(let x=-4;x<=4;x+=2)for(let y=-4;y<=4;y+=2){
    if([8,16,20].includes(x*x+y*y))directions.push([x,y]);
  }
  assert.equal(directions.length,16);
  for(let dx=-range;dx<=range;dx++)for(let dy=-range;dy<=range;dy++){
    const index=(dx+range)*(range*2+1)+dy+range;
    for(const [j,[nx,ny]] of directions.entries()){
      const orientation=Math.sign(dx*ny-dy*nx);
      if(!orientation)continue;
      for(const diagonal of [0,1]){
        const x=(dx*diagonal-nx)/2,y=(dy*diagonal-ny)/2;
        if(!Number.isInteger(x)||!Number.isInteger(y))continue;
        const ex=orientation*(diagonal?-dx-nx:nx);
        const ey=orientation*(diagonal?-dy-ny:ny);
        if(ey>0||ey===0&&ex<=0)continue;
        const vertices=[[x-dx,y-dy],[x,y],[x+nx,y+ny]];
        for(const inside of [0,1])out.push({vertices,inside,bit:index*64+j*4+diagonal*2+inside});
      }
    }
  }
  assert.ok(out.length<=210*210);
  return out;
}

// On elongated straight-to-curve joins the perpendicular connector
// is exactly one pixel long. Two axes and both directions share one
// offset per unsigned slope. Include all interior half-coverage ties.
const side=16, longest=48;
const edgeBytes=(2*range+1)**2*8;
const starts=Buffer.alloc((longest-limit)*side);
const rampStart=edgeBytes+starts.length;
let spans=0;
function longRails(){
  const out=[];
  for(let w=limit+1;w<=longest;w++)for(let h=1;h<=side;h++){
    assert.ok(spans<=255);
    starts[(w-limit-1)*side+h-1]=spans;
    const span=gcd(w,h);
    for(let j=1;2*j<span;j++){
      for(let variant=0;variant<32;variant++){
        const flip=variant&16,dx=(flip?h:w)*(variant&8?-1:1),dy=(flip?w:h)*(variant&4?-1:1);
        const normal=variant&2?-4:4,nx=flip?normal:0,ny=flip?0:normal;
        const x=dx/span*j-nx/2,y=dy/span*j-ny/2;
        const vertices=[[x-dx,y-dy],[x,y],[x+nx,y+ny]];
        out.push({vertices,inside:variant&1,bit:rampStart*8+spans*32+variant});
      }
      spans++;
    }
  }
  return out;
}

function edges(samples,coverage){
  const table=Buffer.alloc(rampStart+spans*4);
  table.set(starts,edgeBytes);
  assert.equal(new Set(samples.map(v=>v.bit)).size,samples.length);
  for(const [i,{bit}] of samples.entries()){
    assert.ok(coverage[i]===127||coverage[i]===128,'Expected a covered midpoint');
    if(coverage[i]===127)table[bit>>3]|=1<<(bit&7);
  }
  return table;
}

const samples=option?[...edgeSamples(),...longRails()]:triangles();
assert.ok(samples.length<=210*210);
const browser=await chromium.launch({channel:'chrome',headless:true});
try {
  const page=await browser.newPage({offline:true});
  const {renderer,results}=await page.evaluate(probes=>{
    const size=1024;
    const canvas=document.createElement('canvas');
    canvas.width=canvas.height=size;
    const gl=canvas.getContext('webgl2',{antialias:false,alpha:true,premultipliedAlpha:true});
    if(!gl)throw Error('WebGL 2 is unavailable');
    const ext=gl.getExtension('WEBGL_debug_renderer_info');
    const renderer=ext?gl.getParameter(ext.UNMASKED_RENDERER_WEBGL):gl.getParameter(gl.RENDERER);
    const program=gl.createProgram();
    function shader(stage,src){
      const sh=gl.createShader(stage);
      gl.shaderSource(sh,src);
      gl.compileShader(sh);
      if(!gl.getShaderParameter(sh,gl.COMPILE_STATUS))throw Error(gl.getShaderInfoLog(sh));
      gl.attachShader(program,sh);
    }
    shader(gl.VERTEX_SHADER,`#version 300 es
      layout(location=0) in vec3 point;
      layout(location=1) in vec2 target;
      out highp float coverage;
      flat out highp vec2 samplePoint;
      void main(){
        gl_Position=vec4(point.xy/512.-1.,0.,1.);
        coverage=point.z;
        samplePoint=target;
      }`);
    shader(gl.FRAGMENT_SHADER,`#version 300 es
      precision highp float;
      in highp float coverage;
      flat in highp vec2 samplePoint;
      out vec4 color;
      void main(){
        if(any(greaterThan(abs(gl_FragCoord.xy-samplePoint),vec2(0.4))))discard;
        color=vec4(coverage,coverage,coverage,1.);
      }`);
    gl.linkProgram(program);
    if(!gl.getProgramParameter(program,gl.LINK_STATUS))throw Error(gl.getProgramInfoLog(program));
    gl.useProgram(program);
    gl.disable(gl.DITHER);
    gl.disable(gl.BLEND);
    gl.bindBuffer(gl.ARRAY_BUFFER,gl.createBuffer());
    for(const [index,components,offset] of [[0,3,0],[1,2,12]]){
      gl.enableVertexAttribArray(index);
      gl.vertexAttribPointer(index,components,gl.FLOAT,false,20,offset);
    }
    const results=[];
    for(const turn of [0,1])for(const offset of [0,1,4]){
      const vertices=[],locations=[];
      for(const [i,[points,inside]] of probes.entries()){
        const x=192+3*(i%210)+offset+0.5;
        const y=192+3*Math.floor(i/210)+offset+0.5;
        locations.push(4*(Math.floor(y)*size+Math.floor(x)));
        for(let j=0;j<3;j++){
          const which=(j+turn+(inside?2:0))%3;
          const weight=Number((which===2)!==Boolean(inside));
          vertices.push(x+points[which][0]/4,y+points[which][1]/4,weight,x,y);
        }
      }
      gl.bufferData(gl.ARRAY_BUFFER,new Float32Array(vertices),gl.STATIC_DRAW);
      gl.clearColor(0,0,0,0);
      gl.clear(gl.COLOR_BUFFER_BIT);
      gl.drawArrays(gl.TRIANGLES,0,3*probes.length);
      const bytes=new Uint8Array(size*size*4);
      gl.readPixels(0,0,size,size,gl.RGBA,gl.UNSIGNED_BYTE,bytes);
      if(gl.getError()!==gl.NO_ERROR)throw Error('Calibration draw failed');
      results.push(locations.map(i=>bytes[i+3]===255?bytes[i]:-1));
    }
    return {results,renderer};
  },samples.map(s=>[s.vertices,s.inside]));
  assert.equal(results.length,6);
  for(const result of results)assert.deepEqual(result,results[0]);
  const bytes=option?edges(samples,results[0]):encode(samples,results[0]);
  writeFileSync(output,bytes,{flag:'wx'});
  console.log(JSON.stringify({renderer,chrome:browser.version(),triangles:samples.length,
    placements:results.length,roundedDown:results[0].filter(x=>x===127).length,
    bytes:bytes.length,sha256:createHash('sha256').update(bytes).digest('hex')}));
} finally {await browser.close()}
