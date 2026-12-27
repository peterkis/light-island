const fs=require('fs'),assert=require('assert/strict'),crypto=require('crypto'),path=require('path');
const out=path.join(__dirname,'..'),probe=path.join(out,'temp','twins'),sha=p=>crypto.createHash('sha256').update(fs.readFileSync(p)).digest('hex');
const read=f=>JSON.parse(fs.readFileSync(f));
const capture=read(path.join(out,'parity','capture.json'));
const source=read(path.join(probe,'sources.json'));
for(let [f,h] of Object.entries(source))assert.equal(sha(path.join('native-island',f)),h);
let count=0,pixels=0,drawn=0,cropped=0;
const tracks=capture.tracks.map(track=>{
 const rows=read(path.join(probe,track.name,'geometry.json'));
 let tfile=path.join(out,'parity/temp',track.name,'timeline.json');
 assert.equal(sha(tfile),track.timeline);
 const t=read(tfile);
 assert.equal(rows.length,track.frames);
 assert.deepEqual(rows.map(r=>r.id),t.frames.map(r=>r.id));
 for(let r of rows){assert.equal(r.height,t.height);assert.equal(r.width,t.width);assert.ok(r.rows<=r.height&&r.rows>0);count++;pixels+=r.height*r.width;drawn+=r.rows*r.width;if(r.rows<r.height)cropped++}
 return {...track,steps:undefined,trimmed:rows.filter(r=>r.rows<r.height).length,min:Math.min(...rows.map(r=>r.rows)),max:Math.max(...rows.map(r=>r.rows))}
});
assert.equal(count,2354);
const result={status:'PASS',scope:'Candidate vs full-height no-glyph-cache control in isolated Rust. Byte-exact complete premultiplied BGRA buffer, same hit list, polygons, scroll range, luminance sampling policy and next wake instant. No reference PNG input. Distinct from original Chrome vs Rust.',count,pixels,drawn,cropped,source,tracks,probe:sha(__dirname+'/twins.cjs'),executable:sha(path.join(out,'temp/twins.exe'))};
fs.writeFileSync(path.join(__dirname,'twins.json'),JSON.stringify(result,null,2)+'\n',{flag:'wx'});console.log({count,pixels,drawn,cropped,saved:1-drawn/pixels})
