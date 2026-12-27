# /// script
# requires-python = ">=3.11"
# dependencies = ["pillow>=10", "psutil>=6"]
# ///
"""Run the unchanged three-way driver. Retain timing records on failure."""
from pathlib import Path
import json
import runpy
import sys

root=Path(__file__).resolve().parents[3]
sys.path.insert(0,str(root/"scripts"))
base=Path(sys.argv[sys.argv.index("--output")+1]).resolve()
fresh=not base.exists()
try:
    runpy.run_path(str(root/"scripts/compare-island-performance.py"),run_name="__main__")
except Exception as exc:
    tb=exc.__traceback__
    while tb is not None:
        if fresh and tb.tb_frame.f_code.co_name=="trace_desktop" and (base/"results.json").is_file():
            state=tb.tb_frame.f_locals
            data={k:state[k] for k in ("opened","i","results","frame","lead","first","last","points")
                  if k in state}
            with (base/"incomplete-desktop.json").open("x",encoding="utf-8") as out:
                json.dump(data,out,indent=2)
            break
        tb=tb.tb_next
    raise
