// Transparent stand-alone glyphs only. No UI reference image or telemetry.
const fs=require('node:fs'),path=require('node:path'),React=require('react'),{chromium}=require('@playwright/test'),{renderToStaticMarkup}=require('react-dom/server'),icons=require('lucide-react');
const jobs=[];
for(const [scale,sx,sy]of [[1,0,0],[1,.25,.125],[1,.375,.5],[.96,0,0],[.987,.0625,.125],[.9992,0,0],[1.25,0,.375],[1.5,0,0]]){
 function add(name,px,base,stroke,svg,extras={}){
   let size=px*scale;
   if(size>62)return;
   const x=(64-size)/2+sx,y=(64-size)/2+sy;
   jobs.push({name,base,stroke,svg,size,x,y,...extras});
 }
 for(let [name,size,stroke] of [['timer',16,1.75],['timer',20,1.75],['heart-pulse',16,1.75],['heart-pulse',28,1.75],['file-heart',24,1.75],['arrow-up-right',15,2],['arrow-left',18,1.75],['check',22,2],['flame',15,2],['ellipsis',20,1.75],['play',20,1.75],['square',20,1.75],['eye-off',24,1.75],['x',12,1.75],['activity',16,1.75],['flask-conical',12,1.75],['flask-conical',24,1.75]]){
  const symbol=icons[name.replace(/(^|-)([a-z])/g,(_,p,x)=>x.toUpperCase())];
  const svg=renderToStaticMarkup(React.createElement(symbol,{size,color:'#fff',strokeWidth:stroke}));
  add(name,size,24,stroke,svg);
 }
 add('menu',14,14,2,'<svg xmlns="http://www.w3.org/2000/svg" width="14" height="14" viewBox="0 0 14 14"><path d="M3 5L7 9L11 5" stroke="#fff" stroke-width="2" fill="none"/></svg>');
 for(let [px,base,radius,stroke] of [[36,36,15,3],[24,44,18,2.5],[52,44,18,2.5]]){
    const circumference=Math.PI*radius*2,len=base===36?94.2:circumference,c=base/2;
    const fractions=[-1,1,...Array.from({length:19},(_,i)=>(i+1)/20)];
    for(let f of fractions){
      const dashes=f<0?'':'stroke-dasharray="'+len+'" stroke-dashoffset="'+len*(1-f)+'"';
      const svg='<svg width="'+px+'" height="'+px+'" viewBox="0 0 '+base+' '+base+'" xmlns="http://www.w3.org/2000/svg">'+
             '<circle cx="'+c+'" cy="'+c+'" r="'+radius+'" transform="rotate(-90 '+c+' '+c+')" fill="none" stroke="#fff" stroke-width="'+stroke+'" stroke-linecap="round" '+dashes+'/></svg>';
      add('arc'+px+(f<0?'track':f===1?'full':'partial'),px,base,stroke,svg,{radius,dash:f>=0,ratio:f<0?1:f*len/circumference});
    }
 }
}
(async()=>{
const b=await chromium.launch({channel:'chrome',headless:true});
try{
const p=await b.newPage({offline:true,viewport:{width:1024,height:768}});
const data=await p.evaluate(async jobs=>{
 const c=document.createElement('canvas');c.width=64*24;c.height=64*Math.ceil(jobs.length/24);
 const ctx=c.getContext('2d');
 for(const [i,{svg,x,y,size}]of jobs.entries()){
    const image=new Image();
    image.src='data:image/svg+xml;charset=utf-8,'+encodeURIComponent(svg);
    await image.decode();
    ctx.setTransform(size/image.width,0,0,size/image.height,x+i%24*64,y+Math.floor(i/24)*64);
    ctx.drawImage(image,0,0);
 }
 return c.toDataURL().split(',')[1];
},jobs);
const folder=path.resolve(__dirname,'../temp/marks');
fs.mkdirSync(folder,{recursive:true});
fs.writeFileSync(path.join(folder,'synthetic.json'),JSON.stringify(jobs.map(({svg,...metadata})=>metadata)),{flag:'wx'});
fs.writeFileSync(path.join(folder,'synthetic.png'),Buffer.from(data,'base64'),{flag:'wx'});
console.log(b.version(),jobs.length);
}finally{await b.close()}
})().catch(e=>{console.error(e);process.exitCode=1})
