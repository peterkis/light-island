import assert from 'node:assert/strict';
import {readFileSync,copyFileSync,mkdirSync,writeFileSync,constants} from 'node:fs';
import {createHash} from 'node:crypto';
import {join,relative,resolve} from 'node:path';
import {fileURLToPath} from 'node:url';

const ev=fileURLToPath(new URL('..',import.meta.url));
const root=resolve(ev,'../..');
const archived=resolve(ev,'../rust-island-gpu-20261226/parity');
const out=join(ev,'original');
const digest=f=>createHash('sha256').update(readFileSync(f)).digest('hex');
const raw=p=>JSON.parse(readFileSync(p,'utf8'));
const capture=raw(join(archived,'capture.json'));
const differences=[];
for(const [path,sha] of Object.entries(capture.sha256)){
    if(digest(join(root,path))!==sha)differences.push(path);
}
const tracks=capture.tracks;
assert.equal(tracks.length,8);
assert.equal(tracks.reduce((sum,t)=>sum+t.frames,0),2354);
mkdirSync(out);
const copy=p=>copyFileSync(join(archived,p),join(out,p),constants.COPYFILE_EXCL);
copy('capture.json');
for(const {name,timeline,frames} of tracks){
    assert.match(name,/^[a-z]+$/);
    const dir=join('temp',name);
    mkdirSync(join(out,dir,'reference'),{recursive:true});
    copy(join(dir,'timeline.json'));
    copy(join(dir,'browser.json'));
    assert.equal(digest(join(out,dir,'timeline.json')),timeline);
    const originals=raw(join(out,dir,'browser.json'));
    assert.equal(originals.length,frames);
    for(const frame of originals){
        assert.match(frame.id,/^[a-zA-Z0-9_-]+$/);
        const path=join(dir,'reference',frame.id+'.png');
        copy(path);
        assert.equal(digest(join(out,path)),frame.sha256);
    }
}
const record={source:relative(root,archived),manifest:digest(join(out,'capture.json')),
    chrome:capture.chrome,frames:2354,tracks:8,changedCaptureInputs:differences};
console.log(record);
writeFileSync(join(out,'frozen-reference.json'),JSON.stringify(record,null,2)+'\n',{flag:'wx'});
