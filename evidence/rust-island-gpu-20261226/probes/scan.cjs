const fs=require('fs'),path=require('path'),{PNG}=require('playwright-core/lib/utilsBundle');
const base=path.resolve(__dirname,'../parity/temp');
const g=process.argv[2];
const list=JSON.parse(fs.readFileSync(base+'/'+g+'/lab/geometry.json'));
const result=[];
for(let i=159;i<=258;i++){
 if(i>180&&i<225)continue;
 let q=list[i],st=q.frame.stagger_ms;
 if(st==null)continue;
 const pixels=PNG.sync.read(fs.readFileSync(base+'/lab/reference/'+q.id+'.png'));
 const groups=i<200?[[104,132,2,252]]:[[124,198,3,365],[206,281,4,365],[289,363,5,365],[396,470,7,365],[478,552,8,365]];
 const color=(x,y)=>{let a=4*(y*768+x);return [pixels.data[a],pixels.data[a+2]]};
 for(let [y,b,j,x]of groups){
  let t=Math.min(1,Math.max(0,(st-j*40)/420));
  if(!t||t>=1)continue;
  let f=(1-t)**3,d=f*8,r=Math.floor(d);
  result.push([i,j,Math.round((1-f)*255),d-r,...color(x,y+r),...color(x,b+r),...color(x,y+r+3)]);
 }
}
console.log(JSON.stringify(result));
