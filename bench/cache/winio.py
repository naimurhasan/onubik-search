import ctypes
from ctypes import byref, wintypes

PDH = ctypes.WinDLL("pdh.dll")
KERNEL32 = ctypes.WinDLL("kernel32.dll")

PROCESS_QUERY_LIMITED_INFORMATION = 0x1000


class IoCounters(ctypes.Structure):
    _fields_ = [
        ("read_ops", ctypes.c_ulonglong),
        ("write_ops", ctypes.c_ulonglong),
        ("other_ops", ctypes.c_ulonglong),
        ("read_bytes", ctypes.c_ulonglong),
        ("write_bytes", ctypes.c_ulonglong),
        ("other_bytes", ctypes.c_ulonglong),
    ]


class RawCounter(ctypes.Structure):
    _fields_ = [
        ("status", wintypes.DWORD),
        ("timestamp", wintypes.FILETIME),
        ("first", ctypes.c_longlong),
        ("second", ctypes.c_longlong),
        ("multi", wintypes.DWORD),
    ]


class Process:
    def __init__(self, pid):
        self.handle = KERNEL32.OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, False, pid)
        if not self.handle:
            raise OSError("cannot open process %d" % pid)

    def read(self):
        c = IoCounters()
        if not KERNEL32.GetProcessIoCounters(self.handle, byref(c)):
            raise OSError("GetProcessIoCounters failed")
        return {"logical_ops": c.read_ops, "logical_bytes": c.read_bytes}

    def close(self):
        if self.handle:
            KERNEL32.CloseHandle(self.handle)
            self.handle = None


class Disk:
    def __init__(self, paths):
        self.query = wintypes.HANDLE()
        if PDH.PdhOpenQueryW(None, 0, byref(self.query)) != 0:
            raise OSError("PdhOpenQuery failed")
        self.counters = {}
        for name, path in paths.items():
            h = wintypes.HANDLE()
            if PDH.PdhAddEnglishCounterW(self.query, path, 0, byref(h)) == 0:
                self.counters[name] = h
        PDH.PdhCollectQueryData(self.query)

    def read(self):
        PDH.PdhCollectQueryData(self.query)
        out = {}
        for name, h in self.counters.items():
            raw, kind = RawCounter(), wintypes.DWORD()
            if PDH.PdhGetRawCounterValue(h, byref(kind), byref(raw)) == 0:
                out[name] = raw.first
        return out

    def close(self):
        if self.query:
            PDH.PdhCloseQuery(self.query)
            self.query = None


DISK_COUNTERS = {
    "physical_ops": r"\PhysicalDisk(0 D:)\Disk Reads/sec",
    "physical_bytes": r"\PhysicalDisk(0 D:)\Disk Read Bytes/sec",
}

CACHE_COUNTERS = {
    "standby": r"\Memory\Standby Cache Normal Priority Bytes",
    "available_mb": r"\Memory\Available MBytes",
}


class Gauge(Disk):
    """Same PDH plumbing, read as an absolute value rather than a delta."""

    def __init__(self):
        Disk.__init__(self, CACHE_COUNTERS)


def delta(before, after):
    return {k: after.get(k, 0) - before.get(k, 0) for k in after}
