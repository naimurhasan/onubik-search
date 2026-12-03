import os
import subprocess
import sys

import dockerctl

RAMMAP = os.environ.get("ONUBIK_RAMMAP", r"D:\onubik\tools\RAMMap\RAMMap64.exe")
STANDBY_LIMIT = 500 * 1024 * 1024


def standby_bytes():
    out = subprocess.run(
        ["powershell", "-NoProfile", "-Command",
         "(Get-Counter '\\Memory\\Standby Cache Normal Priority Bytes').CounterSamples[0].CookedValue"],
        capture_output=True, text=True, timeout=120,
    )
    try:
        return int(float(out.stdout.strip()))
    except ValueError:
        return -1


def empty():
    dockerctl.drop_vm_cache()
    before = standby_bytes()
    res = subprocess.run([RAMMAP, "-Et"], capture_output=True, text=True, timeout=300)
    if res.returncode != 0:
        raise RuntimeError(f"RAMMap -Et failed: {res.stderr.strip() or res.stdout.strip()}")
    after = standby_bytes()
    if after > STANDBY_LIMIT:
        raise RuntimeError(f"standby still {after / 1048576:.1f} MB after -Et")
    return before, after


if __name__ == "__main__":
    print(empty(), file=sys.stderr)
