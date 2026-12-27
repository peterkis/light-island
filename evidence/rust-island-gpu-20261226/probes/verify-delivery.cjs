// One receipt ties the executable, the local demonstrations and both kinds
// of measurements together. A successful audit does not change pixel status.
const fs=require('node:fs'),path=require('node:path'),assert=require('node:assert/strict');
const crypto=require('node:crypto'),base=path.resolve(__dirname,'..'),repo=path.join(base,'../..'),dist=path.join(repo,'dist');
const [tag,run]=process.argv.slice(2);
assert.match(tag,/^gpui\d+$/);assert.match(run,/^gpui\d+-final\d+$/);
const read=rel=>JSON.parse(fs.readFileSync(path.join(base,rel+'.json')));
const sha=p=>crypto.createHash('sha256').update(fs.readFileSync(p)).digest('hex');
const item=read(tag+'-delivery'),tree=read(tag+'-tree'),modes=read(tag+'-modes'),qa=read(tag+'-verification');
const app=item.exe;
assert.equal(item.tree,sha(path.join(base,tag+'-tree.json')));
for(const [file,digest]of Object.entries(tree.sha256))assert.equal(sha(path.join(repo,file)),digest,file);
assert.equal(sha(path.join(repo,item.output)),item.archive);
assert.equal(sha(path.join(dist,'desktop/samewave-island.exe')),app);
assert.equal(sha(path.join(dist,'desktop/samewave-workbench.exe')),qa.workbench);
for(const [f,h] of Object.entries(item.files))assert.equal(sha(path.join(dist,'samewave-island-'+tag,f)),h,f);
assert.equal(sha(path.join(repo,'native-island/target/release/samewave-island.exe')),app);
assert.equal(sha(path.join(base,'temp',tag+'.exe')),qa.qa);
assert.equal(qa.release,app);
assert.equal(qa.qa,modes.qaExecutableSHA256);
assert.equal(qa.tests.length,15);assert.equal(qa.verifiedFrames,6556);
for(const t of qa.tests)assert.equal(t.hash,sha(path.join(base,t.label,'results.json')),t.label);
const root='performance/'+run+'/';
const stats=read(root+'summary'),selection=read(root+'selection'),coverage=read(root+'coverage'),chart=read(root+'viewer-check');
assert.equal(stats.status,'MEASURED');
for(let key of ['gpu','cpu'])assert.equal(stats[key].sha256,app);
assert.equal(stats.sourceHash,sha(path.join(base,root,'results.json')));
assert.ok(selection.status==='PASS'&&coverage.status==='PASS'&&coverage.resourceWindows===54);
for(const r of [coverage,selection])assert.equal(r.dataSha256,stats.sourceHash);
assert.equal(chart.tests.length,12);assert.deepEqual(chart.errors,[]);assert.deepEqual(chart.external,[]);
const files={};
function verify(file,expected){
 let absolute=path.join(dist,file),hash=sha(absolute);
 assert.equal(hash,expected,file);
 files[file]={sha256:hash,size:fs.statSync(absolute).size};
}
assert.equal(chart.sha256,sha(path.join(base,root,'comparison.html')));
verify('samewave-'+tag+'-performance.html',chart.sha256);
const overview=read(tag+'-report-check');
assert.equal(overview.status,'PASS');assert.equal(overview.bench,run);
verify('samewave-'+tag+'-report.html',overview.htmlSHA256);
for(const [key,suffix] of [['classic',''],['standard','-standard']]){
 const portable=read(tag+suffix+'-portable'),scope=read(tag+suffix+'-portable-scope');
 assert.equal(portable.status,'PASS');assert.equal(scope.status,'PASS');
 assert.equal(portable.htmlSha256,scope.sha256);
 assert.deepEqual(portable.network,[]);assert.deepEqual(portable.errors,[]);
 assert.ok(scope.phases.length>0);assert.deepEqual(scope.external,[]);
 verify('samewave-island-comparison-'+tag+suffix+'.html',scope.sha256);
 const profile=modes[key],raw=read('parity/'+profile.run+'-scope');
 assert.deepEqual(raw.required,profile.required);assert.equal(profile.matched,2354);
 assert.equal(profile.scope,raw.status);
}
const preview=read(tag+'-effects-check');
assert.equal(preview.states.length,14);assert.deepEqual(preview.errors,[]);assert.deepEqual(preview.external,[]);
const html='samewave-'+tag+'-effects.html',doc=fs.readFileSync(path.join(dist,html),'utf8');
assert.ok(doc.includes(tag));files[html]={sha256:sha(path.join(dist,html)),size:Buffer.byteLength(doc)};
const movie=read('movie30/movie-'+tag),liquid=read('movie30/drag-'+tag);
assert.equal(Number(movie.stream.nb_frames),2194);assert.equal(Number(liquid.stream.nb_frames),528);
assert.ok(!movie.sampleOnly);assert.equal(movie.run,modes.classic.run);assert.equal(movie.exeSha256,qa.qa);
assert.equal(liquid.tag,tag);
verify('samewave-island-motion-'+tag+'.mp4',movie.sha256);
verify('samewave-'+tag+'-liquid.mp4',liquid.sha256);
const result={base:tree.base,tag,sourceFiles:Object.keys(tree.sha256).length,standalone:item.output,sha256:item.archive,executable:app,workbench:qa.workbench,
  visualTest:qa.qa,nativeScenarios:qa.tests.length,desktopPairs:qa.desktopPairs,hardwareCompared:qa.verifiedFrames,
  original:{classic:modes.classic.scope,standard:modes.standard.scope},performance:run,stats:stats.sourceHash,files};
fs.writeFileSync(path.join(base,tag+'-receipt.json'),JSON.stringify(result,null,2)+'\n',{flag:'wx'});
console.log(JSON.stringify(result));
