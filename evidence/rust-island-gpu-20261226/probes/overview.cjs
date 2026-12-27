// Make a compact offline report. The PNGs belong to one hardware drag run.
// Keep the two videos intact and verify every embedded byte against its receipt.
const fs=require('node:fs'),path=require('node:path'),assert=require('node:assert/strict'),crypto=require('node:crypto');
const [tag,bench]=process.argv.slice(2);
assert.match(tag,/^gpui\d+$/);assert.match(bench,/^gpui\d+-final\d+$/);
const base=path.resolve(__dirname,'..'),output=path.resolve(base,'../../dist');
const read=f=>JSON.parse(fs.readFileSync(path.join(base,f+'.json')));
const modes=read(tag+'-modes'),release=read(tag+'-delivery'),validation=read(tag+'-verification');
const summary=read('performance/'+bench+'/summary');
assert.equal(summary.status,'MEASURED');
assert.equal(summary.trials.length,18);
assert.equal(summary.gpu.sha256,release.exe);assert.equal(summary.cpu.sha256,release.exe);
assert.equal(validation.release,release.exe);assert.equal(validation.verifiedFrames,6556);
const d='tether'+tag.slice(4)+'-auto';
const screen=read(d+'/results');
assert.equal(screen.status,'PASS');
const shotNames=['04-parked','05-bridge','06-merged'];
const sha=b=>crypto.createHash('sha256').update(b).digest('hex');
const data=(type,p,h)=>{const b=fs.readFileSync(p);assert.equal(sha(b),h,p);return 'data:'+type+';base64,'+b.toString('base64')};
const shots=Object.fromEntries(['park','bridge','merged'].map((k,i)=>{
 const frame=screen.frames.find(x=>x.frame===shotNames[i]);
 assert.ok(frame);
 return [k,data('image/png',path.join(base,d,frame.frame+'.png'),frame.sha256)];
}));
const film={
 drag:data('video/mp4',path.join(output,'samewave-'+tag+'-liquid.mp4'),read('movie30/drag-'+tag).sha256),
 classic:data('video/mp4',path.join(output,'samewave-island-motion-'+tag+'.mp4'),read('movie30/movie-'+tag).sha256)
};
const series=[summary.original,summary.cpu,summary.gpu];
const cost=Object.fromEntries(Object.entries({idle:'idle',active:'openClose',timer:'countdown'}).map(([name,k])=>[
 name,series.map(m=>{const p=m.phases[k];return [p.tree.cpuMachinePct.median,p.tree.privateMiB.median,p.tree.workingSetMiB.median,p.gpu.busiestEnginePct.median]})
]));
const response=series.map(s=>[s.firstRegionMs.median,s.desktop.open.latencyMs.median,s.desktop.open.intervalMs.p95,s.desktop.close.latencyMs.median,s.desktop.close.intervalMs.p95]);
const frames=['standard','classic'].map((m,i)=>{const p=modes[m];assert.ok(['RED','PASS'].includes(p.scope));return [
 i?'旧圆环':'默认拖放',p.required.exact,p.required.frames,p.required.changed,p.required.changed*100/p.required.visible,p.motion.mismatched]});
const rest=modes.classic.shellSettledExact+' / '+modes.classic.shellSettled;
const gpu=read('parity/'+modes.standard.run).tracks[0].renderer;
const platform='Windows 11　·　'+summary.display.join(' × ')+'　·　'+summary.dpi+' DPI　·　'+gpu.adapter;
const links={effects:'samewave-'+tag+'-effects.html',standard:'samewave-island-comparison-'+tag+'-standard.html',classic:'samewave-island-comparison-'+tag+'.html',perf:'samewave-'+tag+'-performance.html'};
for(const a of Object.values(links))assert.ok(fs.statSync(path.join(output,a)).isFile());
const result={tag,bench,strict:modes.classic.scope==='PASS'&&modes.standard.scope==='PASS',sha:release.exe,rest,platform,links,frames,cohorts:series.length,response,cost,shots,film};
const html=fs.readFileSync(path.join(__dirname,'overview.html'),'utf8').replace('/*DATA*/null',()=>JSON.stringify(result).replaceAll('<','\\u003c'));
const file=path.join(output,'samewave-'+tag+'-report.html');
fs.writeFileSync(file,html,{flag:'wx'});
console.log(file,Buffer.byteLength(html),sha(html));
