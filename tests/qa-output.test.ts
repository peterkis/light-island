import {mkdtempSync,readFileSync,rmSync,writeFileSync} from 'node:fs';
import {tmpdir} from 'node:os';
import {join} from 'node:path';
import {expect,it,vi} from 'vitest';
import {createQaOutput} from '../scripts/qa-output.mjs';

it('QA output uses a fresh evidence directory and cannot reopen prior captures or follow unsafe paths',()=>{
 const root=mkdtempSync(join(tmpdir(),'samewave-output-'));
 const create=(output?:string)=>createQaOutput('fixture',output,root);
 try{
  vi.stubEnv('ISLAND_QA_OUTPUT',undefined);
  expect(create()).toMatch(/^evidence\/fixture-\d{4}-/);
  const name='evidence/qa-fixture-20261227/static_01';
  vi.stubEnv('ISLAND_QA_OUTPUT',name);
  expect(create()).toBe(name);
  const original=join(root,name,'RESULTS.json');
  writeFileSync(original,'original');
  expect(()=>create(name)).toThrow(/EEXIST/);
  expect(readFileSync(original,'utf8')).toBe('original');
  for(const path of ['../outside','evidence/../outside',"evidence/unsafe'path",'evidence/','C:/other']){
   expect(()=>create(path)).toThrow('Use a new directory');
  }
  writeFileSync(join(root,'evidence','ordinary-file'),'unrelated');
  expect(()=>create('evidence/ordinary-file/result')).toThrow('Unsafe QA output parent');
 }finally{
  vi.unstubAllEnvs();
  rmSync(root,{recursive:true,force:true});
 }
});
