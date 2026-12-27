const fs=require('fs'),path=require('path');
const cp=require('child_process');
const root=path.resolve(__dirname,'..','temp'),d=path.join(root,'measure'),exe=process.argv[2],tag=process.argv[3];
const tracks=process.argv.slice(4);
if(!tracks.length)throw Error('no tracks');
if(!/^[-a-zA-Z0-9_]+$/.test(tag))throw Error('tag');
const folder=path.join(d,tag);
if(fs.existsSync(folder))throw Error('exists');
fs.mkdirSync(folder,{recursive:true});
let log={tag,exe,tracks,sha256:require('crypto').createHash('sha256').update(fs.readFileSync(exe)).digest('hex')};
let start=Date.now();
for(let tr of tracks) {
 const [t,begin='',end='']=tr.split(':');
 if(!/^\w+$/.test(t))throw Error(tr);
 const input=path.resolve(__dirname,'../parity/temp',t,'timeline.json');
 const out=path.join(folder,t);
 const env={...process.env,FIRST:begin,END:end};
 cp.execFileSync(exe,['--render-parity',input,out],{windowsHide:true,env,stdio:'inherit',timeout:100000});
}
log.durationMs=Date.now()-start;
fs.writeFileSync(path.join(folder,'log.json'),JSON.stringify(log,null,2)+'\n');
console.log(tag,log.durationMs+'ms')
