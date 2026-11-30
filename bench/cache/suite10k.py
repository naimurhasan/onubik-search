import argparse
import concurrent.futures
import json
import os
import re
import subprocess
import sys
import time
import urllib.parse
import urllib.request

HERE = os.path.dirname(os.path.abspath(__file__))
if HERE not in sys.path:
    sys.path.insert(0, HERE)

import winio

DEFAULT_DATA = r"D:\onubik\data"
DEFAULT_OUT = os.path.join(os.path.dirname(HERE), "cache-data-10k")
DEFAULT_BASE = os.environ.get("ONUBIK_BASE", "http://127.0.0.1:8080")
DEFAULT_RAMMAP = os.environ.get("ONUBIK_RAMMAP", r"D:\onubik\tools\RAMMap\RAMMap64.exe")
DEFAULT_RESTART = os.environ.get("ONUBIK_RESTART", r"D:\onubik\restart-serve.ps1")
DEFAULT_DISKSPD = os.environ.get("ONUBIK_DISKSPD", r"D:\onubik\tools\diskspd\amd64\diskspd.exe")
STANDBY_LIMIT_BYTES = 500 * 1024 * 1024


def ask(base, q, timeout=300):
    url = f"{base}/api/search?q={urllib.parse.quote(q)}"
    start = time.perf_counter()
    with urllib.request.urlopen(url, timeout=timeout) as r:
        body = json.loads(r.read().decode("utf-8"))
    return (time.perf_counter() - start) * 1000.0, body


def server_pid():
    out = subprocess.run(
        [
            "powershell",
            "-NoProfile",
            "-Command",
            "(Get-Process onubik -EA SilentlyContinue | Select-Object -First 1).Id",
        ],
        capture_output=True,
        text=True,
    ).stdout.strip()
    return int(out) if out.isdigit() else 0


def attach_counters():
    pid = server_pid()
    proc = winio.Process(pid) if pid else None
    try:
        disk = winio.Disk(winio.DISK_COUNTERS)
    except OSError:
        disk = None
    return proc, disk


def probe(base, q, proc, disk):
    before_p = proc.read() if proc else {}
    before_d = disk.read() if disk else {}
    wall, body = ask(base, q)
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


def empty_standby(rammap_exe):
    gauge = winio.Gauge()
    try:
        before = gauge.read().get("standby", 0)
        res = subprocess.run([rammap_exe, "-Et"], capture_output=True, text=True, timeout=180)
        if res.returncode != 0:
            raise RuntimeError(
                f"RAMMap -Et failed (exit {res.returncode}): {res.stderr.strip() or res.stdout.strip()}"
            )
        time.sleep(2.0)
        after = gauge.read().get("standby", 0)
        if after >= STANDBY_LIMIT_BYTES:
            raise RuntimeError(
                f"Standby list still {after / (1024 * 1024):.1f} MB after RAMMap -Et "
                f"(limit {STANDBY_LIMIT_BYTES / (1024 * 1024):.0f} MB). Run elevated as Administrator."
            )
        return before, after
    finally:
        gauge.close()


def verify_cold_rows(path, label):
    data = json.load(open(path, encoding="utf-8"))
    rows = data.get("rows", [])
    bad = [
        r.get("standby_after", -1)
        for r in rows
        if r.get("standby_after", 0) >= STANDBY_LIMIT_BYTES or "standby_after" not in r
    ]
    if bad:
        raise RuntimeError(
            f"{label}: {len(bad)}/{len(rows)} rows had standby_after >= 500 MB "
            f"(max={max(bad) / (1024 * 1024):.1f} MB). Run elevated as Administrator."
        )


def gen_disjoint_queries(catalog, out_dir):
    specs_plan = [
        ("queries_exp1.json", 500, 120, 11, 0),
        ("queries_exp2_3.json", 4000, 700, 12, 20000),
        ("queries_exp4.json", 200, 60, 13, 60000),
        ("queries_exp5.json", 1200, 220, 14, 80000),
    ]
    seen = set()
    paths = {}
    for idx, (fname, target_n, per_lang, seed, skip) in enumerate(specs_plan, start=1):
        raw_path = os.path.join(out_dir, f"_raw_{fname}")
        out_path = os.path.join(out_dir, fname)
        subprocess.run(
            [sys.executable, os.path.join(HERE, "gen_queries.py"), catalog, raw_path, str(per_lang), str(seed), str(skip)],
            check=True,
        )
        raw = json.load(open(raw_path, encoding="utf-8"))
        filtered = []
        for s in raw:
            q = s["q"]
            if q in seen:
                continue
            seen.add(q)
            filtered.append(s)
            if len(filtered) >= target_n:
                break
        os.remove(raw_path)
        if len(filtered) < target_n:
            raise RuntimeError(f"Generated only {len(filtered)}/{target_n} disjoint queries for {fname}")
        json.dump(filtered, open(out_path, "w", encoding="utf-8"), ensure_ascii=False, indent=1)
        paths[idx] = out_path
    return paths


def measure_env(base, rammap, restart):
    env = os.environ.copy()
    env["ONUBIK_BASE"] = base
    env["ONUBIK_RAMMAP"] = rammap
    env["ONUBIK_RAMMAP_FLAG"] = "-Et"
    env["ONUBIK_RESTART"] = restart
    env["ONUBIK_REPEATS"] = "6"
    return env


def run_exp1(q_path, out_path, env):
    subprocess.run(
        [sys.executable, os.path.join(HERE, "measure.py"), q_path, "firsttouch", out_path, "500"],
        env=env,
        check=True,
    )
    verify_cold_rows(out_path, "Exp 1 (firsttouch)")


def run_exp2_cold_sweep(q_path, out_path, base, rammap):
    specs = json.load(open(q_path, encoding="utf-8"))[:4000]
    before, after = empty_standby(rammap)
    proc, disk = attach_counters()
    gauge = winio.Gauge()
    started = time.time()
    rows = []
    try:
        for i, s in enumerate(specs):
            try:
                r = probe(base, s["q"], proc, disk)
            except Exception as e:
                r = {"q": s["q"], "error": str(e)}
            r.update(cat=s["cat"], lang=s["lang"])
            if i % 200 == 0:
                r["standby_sample"] = gauge.read().get("standby", 0)
            rows.append(r)
        standby_end = gauge.read().get("standby", 0)
    finally:
        if proc:
            proc.close()
        if disk:
            disk.close()
        gauge.close()
    elapsed = round(time.time() - started, 1)
    json.dump(
        {
            "mode": "cold_sweep",
            "n": len(rows),
            "elapsed_s": elapsed,
            "standby_before": before,
            "standby_after": after,
            "standby_end": standby_end,
            "rows": rows,
        },
        open(out_path, "w", encoding="utf-8"),
        ensure_ascii=False,
    )
    print(f"cold_sweep: {len(rows)} queries in {elapsed:.0f} s -> {out_path}")


def run_exp3_warm_sweep(q_path, out_path, env):
    subprocess.run(
        [sys.executable, os.path.join(HERE, "measure.py"), q_path, "warm", out_path, "4000"],
        env=env,
        check=True,
    )


def run_exp4_restart(q_path, out_path, env):
    subprocess.run(
        [sys.executable, os.path.join(HERE, "measure.py"), q_path, "restart", out_path, "200"],
        env=env,
        check=True,
    )
    verify_cold_rows(out_path, "Exp 4 (restart)")


def run_exp5_concurrency(q_path, out_path, base):
    specs = json.load(open(q_path, encoding="utf-8"))[:1200]
    levels = [1, 2, 4, 8]
    per_level = 300
    started = time.time()
    batches = []
    for idx, conc in enumerate(levels):
        batch_specs = specs[idx * per_level : (idx + 1) * per_level]
        proc, disk = attach_counters()
        before_p = proc.read() if proc else {}
        before_d = disk.read() if disk else {}
        t0 = time.perf_counter()

        def worker(s):
            try:
                wall, body = ask(base, s["q"])
                stages = {k.strip(): v for k, v in body.get("stage_us", [])}
                return {
                    "q": s["q"],
                    "cat": s["cat"],
                    "lang": s["lang"],
                    "wall_ms": round(wall, 3),
                    "server_ms": body.get("took_ms", 0),
                    "hits": len(body.get("hits", [])),
                    "stage_us": stages,
                }
            except Exception as e:
                return {"q": s["q"], "cat": s["cat"], "lang": s["lang"], "error": str(e)}

        with concurrent.futures.ThreadPoolExecutor(max_workers=conc) as pool:
            rows = list(pool.map(worker, batch_specs))

        batch_s = time.perf_counter() - t0
        after_p = proc.read() if proc else {}
        after_d = disk.read() if disk else {}
        if proc:
            proc.close()
        if disk:
            disk.close()
        batches.append(
            {
                "concurrency": conc,
                "n": len(rows),
                "elapsed_s": round(batch_s, 3),
                "qps": round(len(rows) / batch_s, 2) if batch_s > 0 else 0.0,
                "io": winio.delta(before_p, after_p) if proc else {},
                "disk": winio.delta(before_d, after_d) if disk else {},
                "rows": rows,
            }
        )
        print(f"concurrency={conc}: {len(rows)} queries in {batch_s:.2f} s ({batches[-1]['qps']} qps)")

    json.dump(
        {
            "mode": "concurrency",
            "n": sum(b["n"] for b in batches),
            "elapsed_s": round(time.time() - started, 1),
            "batches": batches,
        },
        open(out_path, "w", encoding="utf-8"),
        ensure_ascii=False,
    )


def parse_diskspd_output(text):
    m = re.search(
        r"Read IO[\s\S]*?total:\s+\d+\s+\|\s+(\d+)\s+\|\s+([\d.]+)\s+\|\s+([\d.]+)",
        text,
    )
    iops = float(m.group(3)) if m else 0.0
    mib_s = float(m.group(2)) if m else 0.0
    lat = {}
    for pct in ("avg", "50th", "90th", "99th", "max"):
        pm = re.search(rf"^\s*{pct}\s+\|\s+([\d.]+)", text, re.MULTILINE)
        if pm:
            lat[pct] = float(pm.group(1))
    return iops, mib_s, lat


def run_exp6_diskspd(diskspd_exe, out_path, test_file=r"D:\onubik\diskspd_10k.dat"):
    runs = [
        ("Random 4K QD1", ["-c256M", "-d15", "-W5", "-r", "-b4K", "-o1", "-t1", "-Sh", "-L", test_file]),
        ("Random 4K QD4", ["-c256M", "-d15", "-W5", "-r", "-b4K", "-o4", "-t1", "-Sh", "-L", test_file]),
        ("Random 4K QD16", ["-c256M", "-d15", "-W5", "-r", "-b4K", "-o16", "-t1", "-Sh", "-L", test_file]),
        ("Sequential 1M QD1", ["-c256M", "-d15", "-W5", "-b1M", "-o1", "-t1", "-Sh", "-L", test_file]),
    ]
    results = []
    started = time.time()
    try:
        for label, args in runs:
            res = subprocess.run([diskspd_exe] + args, capture_output=True, text=True, check=True)
            iops, mib_s, lat = parse_diskspd_output(res.stdout)
            results.append({"pattern": label, "iops": iops, "mib_s": mib_s, "latency_ms": lat})
            print(f"diskspd {label}: {iops:.2f} IOPS, {mib_s:.2f} MiB/s")
    finally:
        if os.path.exists(test_file):
            os.remove(test_file)
    json.dump(
        {"mode": "diskspd", "elapsed_s": round(time.time() - started, 1), "runs": results},
        open(out_path, "w", encoding="utf-8"),
        indent=2,
    )


def main():
    ap = argparse.ArgumentParser(description="Run the 10,000-query Onubik benchmark suite.")
    ap.add_argument("--data", default=DEFAULT_DATA, help="Data root containing catalog.sqlite")
    ap.add_argument("--out", default=DEFAULT_OUT, help="Output directory for raw JSON")
    ap.add_argument("--base", default=DEFAULT_BASE, help="Server base URL")
    ap.add_argument("--rammap", default=DEFAULT_RAMMAP, help="Path to RAMMap64.exe")
    ap.add_argument("--restart", default=DEFAULT_RESTART, help="Path to restart-serve.ps1")
    ap.add_argument("--diskspd", default=DEFAULT_DISKSPD, help="Path to diskspd.exe")
    ap.add_argument("--only", default="1,2,3,4,5,6", help="Comma-separated experiment numbers to run")
    args = ap.parse_args()

    os.makedirs(args.out, exist_ok=True)
    selected = {int(x.strip()) for x in args.only.split(",") if x.strip()}
    catalog = os.path.join(args.data, "catalog.sqlite")

    urllib.request.urlopen(args.base + "/healthz", timeout=5).read()

    q_paths = {
        1: os.path.join(args.out, "queries_exp1.json"),
        2: os.path.join(args.out, "queries_exp2_3.json"),
        3: os.path.join(args.out, "queries_exp4.json"),
        4: os.path.join(args.out, "queries_exp5.json"),
    }
    if not all(os.path.exists(p) for p in q_paths.values()):
        q_paths = gen_disjoint_queries(catalog, args.out)
    else:
        q_paths = {
            1: q_paths[1],
            2: q_paths[2],
            4: q_paths[3],
            5: q_paths[4],
        }

    env = measure_env(args.base, args.rammap, args.restart)
    suite_start = time.time()
    timings = {}

    if 1 in selected:
        t0 = time.time()
        run_exp1(q_paths[1], os.path.join(args.out, "exp1_firsttouch.json"), env)
        timings["exp1_s"] = round(time.time() - t0, 1)

    if 2 in selected:
        t0 = time.time()
        run_exp2_cold_sweep(q_paths[2], os.path.join(args.out, "exp2_cold_sweep.json"), args.base, args.rammap)
        timings["exp2_s"] = round(time.time() - t0, 1)

    if 3 in selected:
        t0 = time.time()
        run_exp3_warm_sweep(q_paths[2], os.path.join(args.out, "exp3_warm_sweep.json"), env)
        timings["exp3_s"] = round(time.time() - t0, 1)

    if 4 in selected:
        t0 = time.time()
        run_exp4_restart(q_paths[4], os.path.join(args.out, "exp4_restart.json"), env)
        timings["exp4_s"] = round(time.time() - t0, 1)

    if 5 in selected:
        t0 = time.time()
        run_exp5_concurrency(q_paths[5], os.path.join(args.out, "exp5_concurrency.json"), args.base)
        timings["exp5_s"] = round(time.time() - t0, 1)

    if 6 in selected:
        t0 = time.time()
        run_exp6_diskspd(args.diskspd, os.path.join(args.out, "exp6_diskspd.json"))
        timings["exp6_s"] = round(time.time() - t0, 1)

    total_s = round(time.time() - suite_start, 1)
    json.dump(
        {"total_elapsed_s": total_s, "timings_s": timings, "selected": sorted(selected)},
        open(os.path.join(args.out, "meta.json"), "w", encoding="utf-8"),
        indent=2,
    )
    print(f"Suite complete in {total_s:.1f} s -> {args.out}")


if __name__ == "__main__":
    main()
