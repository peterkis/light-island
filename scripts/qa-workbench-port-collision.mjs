import {chromium,expect} from '@playwright/test';
import {WebSocketServer} from 'ws';
import {readFile,mkdir,writeFile} from 'node:fs/promises';
import {createQaOutput} from './qa-output.mjs';
import {createHash} from 'node:crypto';
import {execFileSync} from 'node:child_process';
import assert from 'node:assert/strict';
const out=createQaOutput('workbench-port');
await mkdir(out+'/temp');
const ps=code=>execFileSync('powershell',['-NoProfile','-Command',code],{encoding:'utf8',windowsHide:true});
ps("if(Get-Process -Name samewave-island,samewave-island-legacy,samewave-business,samewave-workbench -ErrorAction SilentlyContinue){throw 'An existing application must not be reused'};if(Get-NetTCPConnection -LocalPort 17326,9224 -State Listen -ErrorAction SilentlyContinue){throw 'An existing endpoint must not be reused'}");
const server=new WebSocketServer({host:'127.0.0.1',port:17326,path:'/events'});let contacts=0;
server.on('connection',socket=>{contacts++;socket.send(JSON.stringify({type:'transport:hello',protocolVersion:2,sourceSessionId:'unrelated-v2-source'}));socket.on('message',()=>socket.send(JSON.stringify({type:'transport:ready',sourceSessionId:'unrelated-v2-source'})));});
await new Promise((resolve,reject)=>{server.once('listening',resolve);server.once('error',reject);});
const sha256=createHash('sha256').update(await readFile('dist/desktop/samewave-workbench.exe')).digest('hex');
let browser,page;const report={pass:false,contactsToUnrelatedV2:0};
try{
 const app=JSON.parse(ps(`$ErrorActionPreference='Stop';$taskTemp=[IO.Path]::GetFullPath('${out}/temp');$env:TEMP=$taskTemp;$env:TMP=$taskTemp;$env:ISLAND_DEMO_PORT='17326';$taskExe=[IO.Path]::GetFullPath('dist/desktop/samewave-workbench.exe');$p=Start-Process -FilePath $taskExe -ArgumentList '--qa-cdp' -WindowStyle Hidden -PassThru;@{rootPid=$p.Id;startedTicks=$p.StartTime.ToUniversalTime().Ticks.ToString();executable=$taskExe}|ConvertTo-Json -Compress`));
 app.sha256=sha256;report.app=app;await writeFile(out+'/ownership.json',JSON.stringify(app,null,2));
 await expect.poll(async()=>{try{return (await fetch('http://127.0.0.1:9224/json/version',{signal:AbortSignal.timeout(1000)})).ok;}catch{return false;}},{timeout:15000}).toBe(true);
 assert(Number.isSafeInteger(app.rootPid)&&/^\d+$/.test(app.startedTicks));
 ps(`$ErrorActionPreference='Stop';$p=Get-Process -Id ${app.rootPid};if($p.Path -ne [IO.Path]::GetFullPath('dist/desktop/samewave-workbench.exe')-or$p.StartTime.ToUniversalTime().Ticks -ne [long]'${app.startedTicks}'){throw 'Application identity changed'};$all=@(Get-CimInstance Win32_Process);$ids=[Collections.Generic.HashSet[int]]::new();[void]$ids.Add(${app.rootPid});do{$added=$false;foreach($item in $all){if($ids.Contains([int]$item.ParentProcessId)-and$ids.Add([int]$item.ProcessId)){$added=$true}}}while($added);$listeners=@(Get-NetTCPConnection -LocalPort 9224 -State Listen);if(-not$listeners.Count-or@($listeners|Where-Object {-not$ids.Contains([int]$_.OwningProcess)}).Count){throw 'CDP ownership mismatch'}`);
 browser=await chromium.connectOverCDP('http://127.0.0.1:9224');page=browser.contexts().flatMap(c=>c.pages()).find(p=>p.url().includes('tauri.localhost/workbench.html?app=workbench'));assert(page);
 // Check the packaged workbench, including the native-only launch entry.
 const launch=page.getByRole('button',{name:'启动／连接灵动岛',exact:true});
 const reader=page.getByRole('heading',{name:'检验报告阅读 · 限时快览',exact:true});
 await expect(launch).toBeVisible();
 await expect(reader).toBeVisible();
 await expect(page.locator('.cs-version')).toHaveText('仅合成数据');
 const toolbar=await page.locator('.cs-experiment-target').evaluate(element=>{
  const label=element.querySelector('label'),range=document.createRange();
  range.selectNodeContents(label.firstChild);
  return {labelLines:new Set(Array.from(range.getClientRects(),box=>Math.round(box.top))).size,
   overflow:element.scrollWidth-element.clientWidth,buttonWidth:element.querySelector('button').getBoundingClientRect().width};
 });
 assert.equal(toolbar.labelLines,1);
 assert(toolbar.overflow<=1);
 report.workbench={launch:await launch.innerText(),reader:await reader.innerText(),scope:await page.locator('.cs-version').innerText(),toolbar};
 await expect(page.getByRole('alert')).toContainText('17326');await expect(page.getByTestId('clinical-island')).toHaveAttribute('data-connection','offline');
 report.status=await page.evaluate(()=>window.__TAURI_INTERNALS__.invoke('workbench_status'));assert.equal(report.status.listening,false);
 report.launchError=await page.evaluate(async()=>{try{await window.__TAURI_INTERNALS__.invoke('launch_island');return null;}catch(error){return String(error);}});assert.match(report.launchError??'',/未监听/);
 ps("if(Get-Process -Name samewave-island -ErrorAction SilentlyContinue){throw 'An offline workbench launched an island'}");report.islandLaunchRefused=true;
 await page.waitForTimeout(1800);assert.equal(contacts,0);report.pass=true;
}finally{
 report.contactsToUnrelatedV2=contacts;await writeFile(out+'/port-collision.json',JSON.stringify(report,null,2));
 if(page)await page.evaluate(()=>window.__TAURI_INTERNALS__.invoke('qa_exit')).catch(()=>{});await browser?.close().catch(()=>{});
 for(const peer of server.clients)peer.terminate();await new Promise(resolve=>server.close(resolve));
 console.log(JSON.stringify({pass:report.pass,contactsToUnrelatedV2:contacts}));
}
