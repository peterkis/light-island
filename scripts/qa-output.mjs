// @ts-check
import {lstatSync,mkdirSync} from 'node:fs';
import {join} from 'node:path';

// The workbench probe also uses this relative name in a PowerShell literal.
// Allow simple components only and never reopen an existing result directory.
/** @param {string} task @param {string} [requested] @param {string} [root] */
export function createQaOutput(task,requested=process.env.ISLAND_QA_OUTPUT,root=process.cwd()){
  const out=requested??`evidence/${task}-${new Date().toISOString().replace(/[:.]/g,'-')}`;
  if(!/^evidence\/[a-zA-Z0-9_-]+(?:\/[a-zA-Z0-9_-]+)*$/.test(out)){
    throw new Error('Use a new directory below evidence/ with only letters, numbers, hyphens and underscores');
  }
  const parts=out.split('/');
  let parent=root;
  for(const name of parts.slice(0,-1)){
    parent=join(parent,name);
    const entry=lstatSync(parent,{throwIfNoEntry:false});
    if(!entry)mkdirSync(parent);
    else if(!entry.isDirectory()||entry.isSymbolicLink())throw new Error('Unsafe QA output parent: '+parent);
  }
  mkdirSync(join(root,out));
  return out;
}
