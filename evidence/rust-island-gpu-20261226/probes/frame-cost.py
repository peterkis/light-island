# /// script
# requires-python = ">=3.11"
# dependencies = ["pillow>=10", "psutil>=6"]
# ///
"""Diagnostic only. Use an instrumented local build to locate render costs."""
import sys,os,subprocess,time,runpy,json
from pathlib import Path
import psutil
root=Path(__file__).resolve().parents[3]
sys.path.insert(0,str(root/'scripts'))
mod=runpy.run_path(str(root/'scripts/compare-island-performance.py'))
from island_gpu_counters import GpuCounters
globals().update({k:mod[k] for k in ['require','applications','listeners','await_ready','windows','owner','USER','source_request','sha','identity','record_resources','process_tree','MIB']})
out=Path(__file__).resolve().parents[1]/'performance'/sys.argv[1]
tag=sys.argv[2]
which=sys.argv[3]
require(tag.isalnum() and which in ('gpu','cpu') and sys.argv[1].isalnum(),'Invalid run')
exe=Path(__file__).resolve().parents[1]/'temp'/tag/'samewave-island.exe'
require(exe.is_file(),'Missing instrument')
port=17330
require(not applications() and not listeners(port) and not out.exists(),'Need unused port and profile')
profile=out/'temp'
roaming=profile/'roaming/local.samewave.island.prototype'
roaming.mkdir(parents=True)
(roaming/'motion-preference.json').write_text('"full"')
(profile/'local').mkdir()
env=dict(os.environ,TIMINGS=str(out),TEMP=str(profile),TMP=str(profile),APPDATA=str(profile/'roaming'),LOCALAPPDATA=str(profile/'local'),ISLAND_DEMO_PORT=str(port),ISLAND_DEMO_URL=f'ws://127.0.0.1:{port}/events')
server=psutil.Popen(['node',str(root/'server/demo-server.mjs')],cwd=root,env=env,creationflags=subprocess.CREATE_NO_WINDOW,stdout=subprocess.DEVNULL)
record=dict(status='SETUP_FAILURE',executable=str(exe),sha256=sha(exe),exe=str(exe),steps=[],serverPid=server.pid,createdServer=server.create_time(),count=5,renderer=which)
proc=None
counters=None
h=None
def send(expand):
    require(server.poll() is None,'Server lost')
    source_request(port,dict(type='clinical:view',mode='timer' if expand else 'compact'))
def metric(k):
    require(h and owner(h)==proc.pid,'Expected standalone window')
    return USER.GetPropW(h,'Samewave.QA.'+k) or 0
try:
    await_ready('Source',lambda: listeners(port)=={server.pid})
    require(not applications() and source_request(port)['clients']==0,'Existing client')
    startup=subprocess.STARTUPINFO()
    startup.dwFlags=subprocess.STARTF_USESHOWWINDOW
    startup.wShowWindow=subprocess.SW_HIDE
    proc=psutil.Popen([str(exe),'--qa-native','--renderer='+which],cwd=root,env=env,startupinfo=startup)
    record.update(pid=proc.pid,created=proc.create_time(),parent=proc.ppid())
    require(identity(proc,record),'Identity')
    h=await_ready('Window',lambda: next((w for w in windows(proc.pid) if USER.GetPropW(w,'Samewave.QA.Online')==1 and USER.GetPropW(w,'Samewave.QA.Renderer')==(1 if which=='gpu' else 2)),None))
    require(metric('Motion')==1,'Need full motion')
    counters=GpuCounters()
    time.sleep(.8)
    record['status']='RED'
    for i in range(record['count']):
        require(identity(proc,record) and listeners(port)=={server.pid} and metric('Scene')==1 and metric('Settled')==1,'Start')
        before=metric('GpuFrames')
        trial=record_resources(proc,2.5,[(0.,lambda:send(True)),(1.25,lambda:send(False))],gpu=counters)
        require(metric('Scene')==1 and metric('Settled')==1 and metric('Renderer')==(1 if which=='gpu' else 2) and (which=='cpu' or metric('GpuFrames')>before+10),'End')
        row=dict(cpu=trial['metrics']['tree']['cpuMachinePct'], private=trial['metrics']['tree']['privateMiB']['max'],
                 gpu=round(trial['gpu']['busiestEnginePct'],3),commit=trial['gpu']['committedMiB']['max'],
                 frames=metric('GpuFrames')-before,filters=metric('FilterFrames'))
        print(which,i,row['frames'],round(row['cpu'],3),flush=True)
        record['steps'].append(row)
    idle=record_resources(proc,3.,gpu=counters)
    record['idle']=dict(gpu=idle['gpu'],tree=idle['metrics']['tree'])
    record['status']='PASS'
finally:
    if counters:counters.close()
    if proc and proc.poll() is None and identity(proc,record):
        if h and owner(h)==proc.pid:USER.PostMessageW(h,0x10,0,0)
        else:proc.terminate()
        record['exit']=proc.wait(timeout=10)
    if server.poll() is None and server.ppid()==os.getpid() and server.create_time()==record['createdServer']:
        server.terminate()
        server.wait(timeout=10)
    record['remaining']=[applications(),sorted(listeners(port))]
    (out/'results.json').write_text(json.dumps(record,indent=2))
    require(record['remaining']==[[],[]] and record.get('exit')==0,'Owned cleanup')
