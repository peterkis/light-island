"""Read machine-local WDDM counters, retaining only the measured process tree."""
import ctypes as C
from ctypes import wintypes as W
import re

PDH = C.WinDLL("pdh")
HANDLE = W.HANDLE
PDH.PdhOpenQueryW.argtypes = [W.LPCWSTR, C.c_size_t, C.POINTER(HANDLE)]
PDH.PdhAddEnglishCounterW.argtypes = [HANDLE, W.LPCWSTR, C.c_size_t, C.POINTER(HANDLE)]
PDH.PdhCollectQueryData.argtypes = [HANDLE]
PDH.PdhGetFormattedCounterArrayW.argtypes = [
    HANDLE, W.DWORD, C.POINTER(W.DWORD), C.POINTER(W.DWORD), C.c_void_p]
PDH.PdhCloseQuery.argtypes = [HANDLE]
DOUBLE = 0x200
MORE_DATA = 0x800007D2
PID = re.compile(r"^pid_(\d+)_", re.I)


class Value(C.Structure):
    _fields_ = [("status", W.DWORD), ("number", C.c_double)]


class Item(C.Structure):
    _fields_ = [("name", W.LPWSTR), ("value", Value)]


def check(status):
    if status:
        raise RuntimeError(f"PDH {status & 0xffffffff:#010x}")


def values(counter, pids):
    size, count = W.DWORD(), W.DWORD()
    for _ in range(3):
        buffer = C.create_string_buffer(size.value) if size.value else None
        status = PDH.PdhGetFormattedCounterArrayW(
            counter, DOUBLE, C.byref(size), C.byref(count), buffer)
        if status & 0xffffffff == MORE_DATA:
            continue
        check(status)
        if not count.value:
            return
        if not buffer or count.value * C.sizeof(Item) > len(buffer):
            raise RuntimeError("Invalid PDH buffer")
        for row in (Item * count.value).from_buffer(buffer):
            match = PID.match(row.name or "")
            if match and int(match.group(1)) in pids and row.value.status in (0, 1):
                yield row.name, row.value.number
        return
    raise RuntimeError("GPU counter set changed repeatedly")


class GpuCounters:
    """Counters of the measured tree. Shared and dedicated allocations stay separate."""
    paths = {
        "engine": r"\GPU Engine(*)\Utilization Percentage",
        "shared": r"\GPU Process Memory(*)\Shared Usage",
        "dedicated": r"\GPU Process Memory(*)\Dedicated Usage",
        "committed": r"\GPU Process Memory(*)\Total Committed",
    }

    def __init__(self):
        self.query = HANDLE()
        self.counters = {}
        check(PDH.PdhOpenQueryW(None, 0, C.byref(self.query)))
        try:
            for name, path in self.paths.items():
                counter = HANDLE()
                check(PDH.PdhAddEnglishCounterW(self.query, path, 0, C.byref(counter)))
                self.counters[name] = counter
            check(PDH.PdhCollectQueryData(self.query))
        except Exception:
            self.close()
            raise

    def sample(self, pids):
        check(PDH.PdhCollectQueryData(self.query))
        result = {}
        engines = {}
        by_type = {}
        for name, counter in self.counters.items():
            rows = list(values(counter, pids))
            if name == "engine":
                for instance, activity in rows:
                    key = PID.sub("", instance)
                    engines[key] = engines.get(key, 0.) + activity
                    kind = key.split("_engtype_")[-1] or "unspecified"
                    by_type[kind] = by_type.get(kind, 0.) + activity
                result["engineInstances"] = len(rows)
            else:
                result[name+"MiB"] = sum(value for _, value in rows) / 1048576.
                result[name+"Instances"] = len(rows)
        result["busiestEnginePct"] = max(engines.values(), default=0.)
        result["engineTotalsPct"] = by_type
        return result

    def close(self):
        if self.query:
            PDH.PdhCloseQuery(self.query)
            self.query = None
