// Measure isolated techniques only. Do not construct a "combined" screenshot
// or a final score from different prototypes. The release gets its own run.
const root=require('node:path').resolve(__dirname,'..'),path=require('node:path');
const fs=require('node:fs'),assert=require('node:assert/strict'),{createHash}=require('node:crypto');
const read=(...args)=>JSON.parse(fs.readFileSync(path.join(root,...args)));
const hash=(...args)=>createHash('sha256').update(fs.readFileSync(path.join(root,...args))).digest('hex');
const base=read('gpui33-modes.json').classic.run;
const check={reference:base,scope:'Isolated tests only. Each prototype compared independently after rendering. No reference input to product.',runs:[]};
for(const name of ['xbase','xmoving','xentire','xcards','xbaligned','xbraw','xiiso','xitex','ximask','xiflat','xlx','xfooter','xgridfloor','xgridround','xopnormal','xopraw','xopround','xopfloor','xlabimgxuv','x34clean','xphase','xphaseHdr','x34b','x34c','xclipbase','xclippixel','xcliparea','xclipouter','xalpha','xalphagrid','xalpharev','x34e','xraw','x34gcheck','xswbase','xswclip','xswfrac','xnumfull','xnumscaled']){
 const dir=['temp','measure',name],file='against-'+base+'.json',q=read(...dir,file);
 assert.equal(q.reference,base);assert.equal(q.run.tag,name);
 const n=q.cases.length, count=q.cases.reduce((n,r)=>n+r.pixels,0);
 assert.equal(n,q.totals.ALL.n);assert.equal(count,q.totals.ALL.count);
 check.runs.push({name,source:q.run.sha256,tracks:q.run.tracks,measurementSHA256:hash(...dir,file),metrics:q.totals.ALL});
}
const glyph=read('temp/measure/x34gcheck/log.json');
const tf={exe:glyph.sha256,properties:['calls','direct','differentDraws','differentPixels','directNs','bitmapNs','failures'],records:{}};
const sum=tf.properties.map(()=>0);
for(const t of glyph.tracks){
 const row=read('temp/measure/x34gcheck',t,'font-check.json');
 tf.records[t]=row;
 for(let i=0;i<row.length;i++)sum[i]+=row[i];
}
assert.equal(sum[0],sum[1]);assert.deepEqual([sum[2],sum[3],sum[6]],[0,0,0]);
check.font={...tf,total:sum};
const vertices={};
for(let id of ['tick1','tick3lines','tick3direct','tick3allLines']){
 const file=id+'-local.json';
 const data=read('temp/check-a1',file);
 vertices[id]={cases:data.length,exact:data.filter(q=>q.n===0).length,
  differentPixels:data.reduce((n,q)=>n+q.n,0),error:data.reduce((n,q)=>n+q.e,0),
  bytes:hash('temp/check-a1',file),checkpoints:data.filter(q=>q.size===22&&[152,184].includes(q.ms))};
}
check.strokes=vertices;
const shadow=fs.readFileSync(path.join(root,'temp/shadow-cost/data.txt'),'utf8').trim().split(/\r?\n/);
assert.equal(shadow[0],'identical 384 cases, 147634605 pixels');
check.shadow={baseline:hash('temp/shadow-cost/old.rs'),prototype:hash('temp/shadow-cost/new.rs'),cases:384,pixels:147634605,different:0,fields:['scale','pass','beforeMs','afterMs'],samples:shadow.slice(1).map(x=>x.split(' ').map(Number))};
assert.equal(check.shadow.baseline,read('gpui33-shared.json')['src-tauri/src/shadow_raster.rs']);
const layouts={};
for(const s of ['timer','activity','swipe','lab','stack']){
 const m=read('temp/layout-p3/'+s+'.json'),original=read('parity/temp',s,'browser.json');
 for(const {index,probe} of m.frames){assert.equal(probe.filter,original[index].filter);assert.equal(probe.scale,original[index].scale);}
 layouts[s]={version:m.version,indices:m.frames.map(x=>x.index),sha256:hash('temp/layout-p3/'+s+'.json')};
}
check.layers=layouts;
fs.writeFileSync(path.join(root,'experiments34.json'),JSON.stringify(check,null,2)+'\n',{flag:'wx'});
console.log(check.runs.length,tf.total||sum,check.shadow.pixels);
