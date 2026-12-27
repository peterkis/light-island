"""Freeze the two release build inputs and the driver separately from dated results."""
from pathlib import Path
from hashlib import sha256
import json
import re
import sys

EV=Path(__file__).resolve().parents[1]
ROOT=EV.parents[1]


def digest(f):
    return sha256(f.read_bytes()).hexdigest()


def files(path):
    for f in path.iterdir():
        if f.is_symlink():
            raise RuntimeError(f"Unexpected linked source {f.name}")
        if f.is_dir():
            if f.name not in {"target","__pycache__"}:
                yield from files(f)
        else:
            yield f


tag=sys.argv[1]
assert re.fullmatch("hybrid[0-9a-z-]+",tag)
paths=[f for name in ["native-island","business-host","shared","scripts/hybrid-qa"] for f in files(ROOT/name)]
paths.extend(ROOT/p for p in [
    "src-tauri/icons/icon.ico","src-tauri/icons/32x32.png","src/clinical/tokens.json",
    "src/clinical/lab-reader/tokens.json","src/clinical/tokens.css",
    "scripts/qa-native-rust.py","scripts/compare-island-performance.py",
    "scripts/qa-hybrid.py","scripts/rust-parity/verify-hybrid.mjs",
    "scripts/rust-parity/compare.mjs","scripts/island_gpu_counters.py",
    "scripts/desktop-app.mjs","scripts/start-prototype.ps1",
    "package.json","package-lock.json",
    "dist/desktop/samewave-island.exe","dist/desktop/samewave-business.exe",
])
paths.extend(EV/"probes"/p for p in ("package.py","guide.md","snapshot.py"))
tree={f.relative_to(ROOT).as_posix():digest(f) for f in sorted(set(paths))}
old=json.loads((EV/"before.json").read_text(encoding="utf-8-sig"))
changes=[name for name,value in tree.items() if name in old and old[name]!=value]
record={"tag":tag,"sha256":tree,"changedAmongPreservedFiles":changes}
outfile=EV/(tag+"-tree.json")
if outfile.exists():
    assert json.loads(outfile.read_text(encoding="utf-8"))==record,"Snapshot no longer current"
else:
    with outfile.open("x",encoding="utf-8") as f:
        json.dump(record,f,ensure_ascii=False,indent=2)
        f.write("\n")
print(len(tree),"files",digest(outfile))
print("changed (overlap only)",*changes,sep="\n")
