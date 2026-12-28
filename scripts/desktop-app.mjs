import {spawn} from 'node:child_process';
import {mkdirSync,copyFileSync} from 'node:fs';
import {resolve} from 'node:path';

const [action='build',target='all',...extra]=process.argv.slice(2);
const projects={
  island: {dir:'native-island',exe:'samewave-island',rust:true},
  business: {dir:'business-host',exe:'samewave-business',rust:true},
  workbench: {dir:'workbench/src-tauri',exe:'samewave-workbench'},
  legacy: {dir:'src-tauri',exe:'samewave-island',suffix:'-legacy'},
};
if(!['build','dev'].includes(action)||(target!=='all'&&!Object.hasOwn(projects,target))){
  throw new Error('Expected build all|island|business|workbench|legacy or dev island|workbench|legacy');
}
if(action==='dev'&&(target==='all'||target==='business')){
  throw new Error('Run dev island to start the on-demand tools or dev workbench for the independent simulator');
}

// Build the helper before the island. Only the island may actually start
// it, via private stdio, when a tool is explicitly requested.
const apps=target==='all'?['business','island','workbench']:target==='island'?['business','island']:[target];
for(const app of apps){
  const project=projects[app];
  const cwd=resolve(project.dir);
  const dev=action==='dev'&&app===target;
  const flags=app==='business'&&app!==target?[]:extra;
  const args=project.rust
    ? [dev?'run':'build','--release','--locked',...(dev&&flags.length?['--']:[]),...flags]
    : [resolve('node_modules/@tauri-apps/cli/tauri.js'),action,...(action==='build'?['--no-bundle']:[]),...flags];
  const code=await new Promise((done,reject)=>{
    const child=spawn(project.rust?'cargo':process.execPath,args,{
      cwd,stdio:'inherit',env:{...process.env,CARGO_BUILD_JOBS:process.env.CARGO_BUILD_JOBS??'1'},
    });
    child.on('error',reject);
    child.on('exit',done);
  });
  if(code!==0){process.exitCode=code??1;break;}
  if(action==='build'){
    mkdirSync('dist/desktop',{recursive:true});
    const source=resolve(cwd,process.env.CARGO_TARGET_DIR??'target','release',project.exe+'.exe');
    copyFileSync(source,resolve('dist/desktop',project.exe+(project.suffix??'')+'.exe'));
  }
}
