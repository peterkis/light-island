const fs=require('fs'),assert=require("node:assert/strict"),crypto=require("node:crypto"),path=require("node:path");
const root=path.resolve(__dirname,'..'),tmp=path.join(root,'temp');
const load=f=>JSON.parse(fs.readFileSync(f)),hash=f=>crypto.createHash('sha256').update(fs.readFileSync(f)).digest('hex');
const data=load(path.join(root,'progression.json')),twins=load(__dirname+'/twins.json');
assert.equal(data.after.id,'run-2026-12-12T23-39-02-150Z');
const runs=key=>data.tracks.find(t=>t.name===key).steps;
const summarize=(tr,phase)=>runs(tr).find(s=>s.step===phase);
let isolated={};
const variants=['r-normal','r-raw','r-quarter','r-outer','r-all'];
for(let p of variants){
 const rows=load(path.join(tmp,p,'geometry.json')).filter(r=>r.id.endsWith('read'));
 assert.equal(rows.length,78);
 isolated[p]={samples:rows.length,from:rows[0].id,to:rows.at(-1).id,changed:rows.reduce((s,r)=>s+r.changed,0),absolute:rows.reduce((s,r)=>s+r.error,0)}
}
const result={
 scope:'Separate probes. Isolated variants are intermediate, not substitutes for the strict full-viewport comparison.',
 geometryAndBitmapProbe:{...twins,sourceVerified:true},
 ringPlacement:isolated,
 compiledResolution: {timer:summarize('timer','collapse'),narrowHeading:summarize('lab','alert'),reader:summarize('lab','read'),shakingControl:summarize('stack','failed')},
 changeCount:data.summary.newExact.length,
 lostExact:data.summary.lostExact.length,
 pixelIncreases:data.summary.pixelIncreases.length,
 errorIncreases:data.summary.errorIncreases.length,
 staticSymbolTests:load(tmp+'/decor.json'),
 probeSha256:Object.fromEntries(['stage.exe','gradient.exe','lcd2.exe','time.exe','time2.exe','twins.exe'].map(f=>[f,hash(tmp+'/'+f)])),
 measurements:{units:'microseconds per synthetic compact tick, mean over 260 measured frames excluding 15 warmup frames, renderer plus DIB write only. Uncontrolled offline clock probe. No native upload or user activity simulated.',
   beforeClockMasks:[{rows:622,total:4287,copy:1121},{rows:39,total:2169,copy:37},{rows:39,total:2415,copy:41},{rows:622,total:4196,copy:1049}],
   reusedClockMasks:[{rows:622,total:1937,copy:1179},{rows:39,total:396,copy:50},{rows:39,total:251,copy:31},{rows:622,total:1882,copy:1174}]}
};
fs.writeFileSync(__dirname+'/summary.json',JSON.stringify(result,null,2)+'\n',{flag:'wx'});console.log(result.compiledResolution)

