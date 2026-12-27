"""Packaging smoke check. No Show requests and no business content."""
import hashlib
import json
import os
from pathlib import Path
import subprocess as sp
import sys
import tempfile
import time

ev = Path(__file__).resolve().parents[1]
exe = Path(sys.argv[1]).resolve()
output=ev/(sys.argv[2]+".json")
assert not output.exists()
assert exe.name=="samewave-business.exe" and ev.parents[1]/"dist" in exe.parents
result={"status":"RED","sha256":hashlib.sha256(exe.read_bytes()).hexdigest(),"launches":[]}
for mode,flags,expect in (("standalone",[],[]),("kit",["--island-child"],[{"op":"ready","version":1}]),
                          ("software",["--island-child","--software"],[{"op":"ready","version":1}])):
    base=tempfile.mkdtemp(dir=ev/"temp")
    env=dict(os.environ,APPDATA=base,LOCALAPPDATA=base,TMP=base,TEMP=base)
    p=sp.Popen([exe,*flags],cwd=exe.parent,env=env,stdin=sp.PIPE,stdout=sp.PIPE,stderr=sp.PIPE,
               creationflags=sp.CREATE_NO_WINDOW)
    entry={"mode":mode,"pid":p.pid}
    result["launches"].append(entry)
    try:
        raw,err=p.communicate(b'{"op":"quit"}\n',timeout=14)
        entry.update(code=p.returncode,stdoutBytes=len(raw),stderrBytes=len(err))
        assert [json.loads(l) for l in raw.splitlines()]==expect
        assert p.returncode==0
    except sp.TimeoutExpired:
        p.kill()
        p.wait()
        raise
    finally:
        output.write_text(json.dumps(result,indent=2),encoding="utf8")
result["status"]="PASS"
output.write_text(json.dumps(result,indent=2),encoding="utf8")
print(result)
