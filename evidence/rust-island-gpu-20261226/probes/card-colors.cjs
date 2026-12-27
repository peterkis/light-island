// Diagnostics use frozen decomposed alpha and geometry only for comparison.
const fs=require('node:fs'),path=require('node:path'),{PNG}=require('playwright-core/lib/utilsBundle');
const tag=process.argv[2],base=path.join(__dirname,'../parity/temp'),folder=path.join(base,tag,'lab');
const poses=JSON.parse(fs.readFileSync(path.join(folder,'geometry.json')));
const rects=JSON.parse(fs.readFileSync(path.join(base,'lab/browser.json'))).find(v=>v.boxes&&v.id.endsWith('-read')).boxes.filter(v=>v.class?.startsWith('lab-row '));
const records=[];
for(const {id,frame:f} of poses){
  if(!id.endsWith('-read')||f.stagger_ms==null||f.content.opacity!==1)continue;
  const images=[path.join(base,'lab/reference'),folder].map(p=>PNG.sync.read(fs.readFileSync(path.join(p,id+'.png'))));
  for(let [i,idx] of [3,4,5,7,8].entries()){
     let offset=8*Math.pow(Math.min(1,Math.max(0,1-(f.stagger_ms-idx*40)/420)),3);
     if(offset===0||offset>=8)continue;
     let opacity=1-offset/8,t=offset%1;
     let top=Math.round(rects[i].y)+Math.floor(offset);
     let bottom=Math.round(rects[i].y+rects[i].height)+Math.floor(offset);
     const scan=y=>images.map(p=>[...p.data.subarray((y*768+389)*4,(y*768+389)*4+3)]);
     records.push({id,i,idx,opacity,t,offset,top,bottom,first:scan(top),last:i===4?null:scan(bottom),body:scan(top+8)});
  }
}
const output=path.join(__dirname,'../temp',tag+'-cells.json');
fs.writeFileSync(output,JSON.stringify(records,null,2)+'\n',{flag:'wx'});
const data=records.filter(v=>v.last&&v.last[0].some((u,i)=>v.last[1][i]!==u));
console.log(records.length,'samples',data.length,'bottom mismatches');
const fields=k=>records.filter(v=>v[k]&&v[k][0].some((u,i)=>v[k][1][i]!==u)).length;
console.log('top',fields('first'),'body',fields('body'));
for(let r of data.slice(0,18))console.log(r.id,r.i,r.offset.toFixed(5),r.t.toFixed(5),r.opacity.toFixed(5),r.last[0].join('.'),r.last[1].join('.'));
