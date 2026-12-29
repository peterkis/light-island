# /// script
# requires-python = ">=3.11"
# dependencies = ["pillow>=10", "psutil>=6"]
# ///
"""Release smoke through the owned island's menu command IDs. No physical input or screen reads."""
import argparse
import json
from pathlib import Path
import sys
from types import SimpleNamespace

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE.parents[1] / "scripts/hybrid-qa"))
from desktop import (ASK, REPORTS, HOST, ISLAND, USER, Probe, applications, cursor,
                     diag, idle_seconds, listeners, native, owner, require, sha)
from reader import Source


def run(backend, output):
    out = output.resolve()
    require(HERE in out.parents and not out.exists(), "Use a fresh result path under this task")
    hashes = {app["name"]: app["sha256"] for app in json.loads((HERE / "desktop.json").read_text("utf-8-sig"))}
    require(sha(HOST) == hashes[HOST.name].lower() and sha(ISLAND) == hashes[ISLAND.name].lower(),
            "Release changed")
    port = 17331
    require(native["desktop_ready"]() and idle_seconds() >= 60 and not applications()
            and not listeners(port), "Desktop or fixture unavailable")
    out.mkdir(parents=True)
    args = SimpleNamespace(business_sha=hashes[HOST.name], island_sha=hashes[ISLAND.name],
                           suite="owned-menu-" + backend)
    p = Probe(out, port, args)
    p.report.update(capture="None", driverSHA256=sha(Path(__file__)),
                    input="WM_COMMAND only to the verified island and WM_CLOSE to verified owned windows",
                    exclusions=p.report["exclusions"] + ["physical input", "foreground and text entry",
                                                        "screen visibility", "report contents"])
    expected = 1 if backend == "gpu" else 2

    def quiet():
        require(native["desktop_ready"]() and idle_seconds() >= 60 and cursor() == p.old_cursor,
                "Desktop no longer idle")

    def open_tool(kind):
        quiet()
        require(owner(p.h) == p.verify("island").pid, "Unowned menu receiver")
        require(kind in (ASK, REPORTS) and USER.PostMessageW(p.h, 0x111, 6 + kind, 0),
                "Could not dispatch menu command")
        p.await_("menu activation", lambda: p.qa("BusinessWindows") & kind, 15)
        pid = p.helper().pid
        def visible_handle():
            return next((h for h in native["windows"](pid) if owner(h) == pid
                         and diag(h, "Kind") == kind and USER.IsWindowVisible(h)), 0)
        h = p.await_("owned visible HWND", visible_handle)
        p.expect(h, "Renderer", expected)
        return h

    try:
        quiet()
        p.launch("--business-idle-ms=1000", "--business-renderer=" + ("auto" if expected == 1 else "cpu"))
        p.await_qa("Online", 2)
        p.report["status"] = "RED"
        ask = open_tool(ASK)
        p.expect(ask, "Input", 0)
        pid = p.helper().pid
        report = open_tool(REPORTS)
        p.expect(report, "Source", 2)
        p.expect(report, "Rows", 1200)
        require(p.helper().pid == pid and p.qa("BusinessWindows") == 3, "Host sharing failed")
        p.passed("two owned windows on requested backend and 1200 local samples",
                 backend=backend, renderer=diag(report, "Renderer"), starts=p.qa("BusinessStarts"))
        p.close(report)
        p.check_tool(ask, ASK)
        with Source(p) as source:
            source.expect("online", 30)
            p.await_qa("Online", 1)
            source.emit("timer")
            deadline = p.deadline()

            def catalog(rows):
                h = open_tool(REPORTS)
                p.expect(h, "Source", 3)
                p.expect(h, "Rows", rows)
                p.expect(h, "Protected", 1)
                p.expect(h, "Items", 0)
                require(p.helper().pid == pid, "Host replaced")
                return h

            h = catalog(1)
            p.passed("live directory replaces samples", rows=diag(h, "Rows"))
            for event in ("delete", "revision", "privacy", "withdraw", "role"):
                source.emit(event)
                p.gone(h, REPORTS)
                p.await_qa("BusinessPending", 0)
                require(p.deadline() == deadline, "Personal deadline changed")
                p.check_tool(ask, ASK)
                if event == "delete":
                    for _ in range(2):
                        empty = catalog(0)
                        p.close(empty)
                    p.passed("empty live directory stays empty on both reopens")
                p.passed("invalidated catalog closes only report window", event=event)
                source.emit("publish")
                h = catalog(1)
        p.await_qa("Online", 2)
        p.gone(h, REPORTS)
        blocked = open_tool(REPORTS)
        p.expect(blocked, "Source", 4)
        p.expect(blocked, "Rows", 0)
        require(p.deadline() == deadline and p.helper().pid == pid, "Lost timer or host")
        p.passed("disconnect stays blocked, no sample fallback, timer unchanged")
        p.close(blocked)
        p.close(ask)
        p.retired()
        p.stop("island")
        p.report["status"] = "PASS"
    except Exception as ex:
        p.report["failure"] = str(ex)
        raise
    finally:
        p.teardown()
    require(p.report["status"] == "PASS", "Unclean exit")


if __name__ == "__main__":
    parser = argparse.ArgumentParser()
    parser.add_argument("--backend", choices=("gpu", "cpu"), required=True)
    parser.add_argument("--output", required=True, type=Path)
    options = parser.parse_args()
    run(options.backend, options.output)
