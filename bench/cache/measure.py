import json
import os
import subprocess
import sys
import time
import urllib.parse
import urllib.request

import winio

BASE = os.environ.get("ONUBIK_BASE", "http://127.0.0.1:8080")
RAMMAP = os.environ.get("ONUBIK_RAMMAP", "")
RAMMAP_FLAG = os.environ.get("ONUBIK_RAMMAP_FLAG", "-Et")
RESTART = os.environ.get("ONUBIK_RESTART", "")


def ask(q, timeout=300):
    url = "%s/api/search?q=%s" % (BASE, urllib.parse.quote(q))
    start = time.perf_counter()
    with urllib.request.urlopen(url, timeout=timeout) as r:
        body = json.loads(r.read().decode("utf-8"))
    return (time.perf_counter() - start) * 1000.0, body


def server_pid():
    out = subprocess.run(
        ["powershell", "-NoProfile", "-Command",
         "(Get-Process onubik -EA SilentlyContinue | Select-Object -First 1).Id"],
        capture_output=True, text=True,
    ).stdout.strip()
    return int(out) if out.isdigit() else 0


def empty_standby(gauge):
    """Returns (before, after) standby bytes so the report can prove it worked."""
    before = gauge.read() if gauge else {}
    if RAMMAP:
        subprocess.run([RAMMAP, RAMMAP_FLAG], capture_output=True, timeout=180)
        time.sleep(2.0)
    after = gauge.read() if gauge else {}
    return before.get("standby", 0), after.get("standby", 0)


def restart_server():
    if RESTART:
        subprocess.run(["powershell", "-NoProfile", "-File", RESTART],
                       capture_output=True, timeout=300)
        for _ in range(120):
            try:
                urllib.request.urlopen(BASE + "/healthz", timeout=3).read()
                return
            except Exception:
                time.sleep(1)


def probe(q, proc, disk):
    before_p = proc.read() if proc else {}
    before_d = disk.read() if disk else {}
    wall, body = ask(q)
    after_p = proc.read() if proc else {}
    after_d = disk.read() if disk else {}
    stages = {k.strip(): v for k, v in body.get("stage_us", [])}
    return {
        "q": q,
        "wall_ms": round(wall, 3),
        "server_ms": body.get("took_ms", 0),
        "hits": len(body.get("hits", [])),
        "effective": body.get("effective_query", ""),
        "stage_us": stages,
        "io": winio.delta(before_p, after_p) if proc else {},
        "disk": winio.delta(before_d, after_d) if disk else {},
    }


def attach():
    pid = server_pid()
    proc = winio.Process(pid) if pid else None
    try:
        disk = winio.Disk(winio.DISK_COUNTERS)
    except OSError:
        disk = None
    return proc, disk


def run_warm(specs):
    proc, disk = attach()
    for s in specs[:40]:
        try:
            ask(s["q"])
        except Exception:
            pass
    rows = []
    for s in specs:
        try:
            r = probe(s["q"], proc, disk)
        except Exception as e:
            r = {"q": s["q"], "error": str(e)}
        r.update(cat=s["cat"], lang=s["lang"])
        rows.append(r)
    return rows


def run_repeat(specs, times):
    proc, disk = attach()
    rows = []
    for s in specs:
        runs = []
        for _ in range(times):
            try:
                runs.append(probe(s["q"], proc, disk))
            except Exception as e:
                runs.append({"error": str(e)})
        rows.append({"q": s["q"], "cat": s["cat"], "lang": s["lang"], "runs": runs})
    return rows


def run_first_touch(specs, times):
    """Empty the file cache, then ask the same query several times in a row."""
    try:
        gauge = winio.Gauge()
    except OSError:
        gauge = None
    rows = []
    for s in specs:
        before, after = empty_standby(gauge)
        proc, disk = attach()
        runs = []
        for _ in range(times):
            try:
                runs.append(probe(s["q"], proc, disk))
            except Exception as e:
                runs.append({"error": str(e)})
        if proc:
            proc.close()
        if disk:
            disk.close()
        rows.append({"q": s["q"], "cat": s["cat"], "lang": s["lang"], "runs": runs,
                     "standby_before": before, "standby_after": after})
    if gauge:
        gauge.close()
    return rows


def run_cold(specs, mode):
    rows = []
    try:
        gauge = winio.Gauge()
    except OSError:
        gauge = None
    for s in specs:
        if mode == "restart":
            restart_server()
        standby_before, standby_after = empty_standby(gauge)
        proc, disk = attach()
        try:
            cold = probe(s["q"], proc, disk)
            warm = probe(s["q"], proc, disk)
        except Exception as e:
            cold, warm = {"error": str(e)}, {"error": str(e)}
        if proc:
            proc.close()
        if disk:
            disk.close()
        rows.append({"q": s["q"], "cat": s["cat"], "lang": s["lang"],
                     "cold": cold, "warm": warm,
                     "standby_before": standby_before, "standby_after": standby_after})
    if gauge:
        gauge.close()
    return rows


def main():
    specs = json.load(open(sys.argv[1], encoding="utf-8"))
    mode = sys.argv[2]
    out = sys.argv[3]
    limit = int(sys.argv[4]) if len(sys.argv) > 4 else len(specs)
    specs = specs[:limit]

    started = time.time()
    if mode == "warm":
        rows = run_warm(specs)
    elif mode == "repeat":
        rows = run_repeat(specs, int(os.environ.get("ONUBIK_REPEATS", "6")))
    elif mode == "firsttouch":
        rows = run_first_touch(specs, int(os.environ.get("ONUBIK_REPEATS", "6")))
    else:
        rows = run_cold(specs, mode)

    json.dump(
        {"mode": mode, "n": len(rows), "elapsed_s": round(time.time() - started, 1),
         "rows": rows},
        open(out, "w", encoding="utf-8"), ensure_ascii=False,
    )
    print("%s: %d queries in %.0f s -> %s" % (mode, len(rows), time.time() - started, out))


main()
