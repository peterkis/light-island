const fs=require('fs'),{PNG}=require('playwright-core/lib/utilsBundle');const base=__dirname+'/../parity/temp',g=process.argv[2],track='lab',poses=JSON.parse(fs.readFileSync(base+'/'+g+'/'+track+'/geometry.json'));
for(let j=3;j<process.argv.length;j++){
 let [a,b,x,i,y0,y1]=process.argv[j].split(',').map(Number);
 for(let n=a;n<=b;n++){
  let r=poses[n],t=r.frame.stagger_ms,part=Math.min(1,Math.max(0,(t-40*i)/420)),st=t==null?0:(1-part)**3;
  let ins=[track+'/reference',g+'/'+track].map(p=>PNG.sync.read(fs.readFileSync(base+'/'+p+'/'+r.id+'.png')));
  let px=(img,y)=>[...img.data.subarray((y*768+x)*4,(y*768+x)*4+3)];
  let diff=[];
  for(let y=y0;y<=y1;y++){let p=px(ins[0],y),q=px(ins[1],y);if(p.some((v,j)=>v!==q[j]))diff.push(y+' '+p.join('.')+'/'+q.join('.'));}
  console.log(n,t,'layer y',+(st*8).toFixed(4),'a',+(1-st).toFixed(4),diff.join(' '));
 }
}
