# /// script
# requires-python = ">=3.11"
# dependencies = ["pillow>=10", "psutil>=6"]
# ///
"""Record machine-wide load for context only. Never select a sample by its value."""
import hashlib
import json
from pathlib import Path
import runpy
import sys
import threading
import time

import psutil

out = Path(sys.argv[sys.argv.index('--output') + 1]).resolve()
root = Path(__file__).resolve().parents[3]
if out.exists() or root/'evidence' not in out.parents:
    raise ValueError('Use a new evidence location')

rows = []
closed = threading.Event()
entry = Path(__file__).with_name('priority-benchmark.py')


def read_load():
    psutil.cpu_percent(interval=None)
    while not closed.wait(1.0):
        rows.append({
            "epoch": round(time.time(),3),
            "systemPct": psutil.cpu_percent(interval=None),
            "availableMiB": round(psutil.virtual_memory().available/1048576,1)
        })


if __name__=='__main__':
    observer = threading.Thread(target=read_load,daemon=True)
    observer.start()
    try:
        runpy.run_path(str(entry),run_name="__main__")
    finally:
        closed.set()
        observer.join()
        if (out/'results.json').exists():
            context={
                "scope":"Machine totals around trials and between launches including the apps and observers. No per-user events or names. Does not filter, normalize, or alter measurements.",
                "source":hashlib.sha256(Path(__file__).read_bytes()).hexdigest(),
                "benchmark":hashlib.sha256(entry.read_bytes()).hexdigest(),
                "measurements":hashlib.sha256((out/'results.json').read_bytes()).hexdigest(),
                "samples":rows
            }
            with (out/'ambient.json').open('x',encoding='utf8') as f:
                json.dump(context,f,indent=2)
                f.write('\n')
