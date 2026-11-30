import json
import os
import sqlite3
import statistics
import sys
import time
import urllib.parse
import urllib.request

REPEATS = int(os.environ.get("ONUBIK_REPEATS", "6"))
BASE = os.environ.get("ONUBIK_BASE", "http://127.0.0.1:8080")
LABEL = os.environ.get("ONUBIK_LABEL", "")
HOST = os.environ.get("ONUBIK_HOST", "")


def fetch(query):
    url = f"{BASE}/api/search?q={urllib.parse.quote(query)}"
    start = time.perf_counter()
    with urllib.request.urlopen(url, timeout=30) as response:
        body = json.load(response)
    return (time.perf_counter() - start) * 1000.0, body


def correction_of(body):
    value = body.get("correction")
    if isinstance(value, dict):
        return next(iter(value))
    return value


def graded(spec, body):
    hits = body["hits"]
    if spec.get("expect_zero"):
        return "pass" if not hits else "fail"
    if not hits:
        return "fail"
    expect = spec.get("expect")
    if not expect:
        return "unjudged"
    titles = [hit["title"] for hit in hits]
    if expect in titles[0]:
        return "pass"
    return "near" if any(expect in title for title in titles[:5]) else "fail"


def measure(spec):
    samples = []
    body = None
    for _ in range(REPEATS):
        wall, body = fetch(spec["q"])
        samples.append((wall, body["took_ms"], dict(body["stage_us"])))
    walls = sorted(s[0] for s in samples)
    hits = body["hits"]
    return {
        "query": spec["q"],
        "category": spec["cat"],
        "expect": spec.get("expect"),
        "cold_ms": round(samples[0][0], 2),
        "wall_p50_ms": round(statistics.median(walls), 2),
        "wall_min_ms": round(walls[0], 2),
        "wall_max_ms": round(walls[-1], 2),
        "server_ms": round(statistics.median(s[1] for s in samples), 2),
        "stage_us": {k: round(statistics.median(s[2].get(k, 0) for s in samples)) for k in samples[-1][2]},
        "n_hits": len(hits),
        "effective_query": body["effective_query"],
        "correction": correction_of(body),
        "top1": hits[0]["title"] if hits else None,
        "top1_score": round(hits[0]["score"], 2) if hits else None,
        "top1_chunk_ord": hits[0]["chunk_ord"] if hits else None,
        "top1_heading": hits[0]["heading_path"] if hits else None,
        "top5": [h["title"] for h in hits[:5]],
        "grade": graded(spec, body),
    }


def percentile(values, fraction):
    if not values:
        return 0.0
    ordered = sorted(values)
    index = min(len(ordered) - 1, int(round(fraction * (len(ordered) - 1))))
    return round(ordered[index], 2)


def tally(rows, key):
    out = {}
    for row in rows:
        out[row[key]] = out.get(row[key], 0) + 1
    return out


def by_category(rows):
    out = {}
    for row in rows:
        out.setdefault(row["category"], []).append(row)
    return {
        name: {
            "n": len(group),
            "grades": tally(group, "grade"),
            "p50_ms": percentile([r["wall_p50_ms"] for r in group], 0.5),
            "p95_ms": percentile([r["wall_p50_ms"] for r in group], 0.95),
            "server_p50_ms": percentile([r["server_ms"] for r in group], 0.5),
            "zero_hit": sum(1 for r in group if r["n_hits"] == 0),
            "corrected": sum(1 for r in group if r["correction"] not in (None, "None")),
        }
        for name, group in out.items()
    }


def stage_totals(rows):
    out = {}
    for row in rows:
        for stage, micros in row["stage_us"].items():
            out[stage] = out.get(stage, 0) + micros
    return {k: round(v / max(1, len(rows)) / 1000.0, 3) for k, v in out.items()}


def tree_bytes(path):
    if os.path.isfile(path):
        return os.path.getsize(path)
    total = 0
    for folder, _, names in os.walk(path):
        for name in names:
            try:
                total += os.path.getsize(os.path.join(folder, name))
            except OSError:
                pass
    return total


def disk(root):
    return {
        name: round(tree_bytes(os.path.join(root, name)) / 1048576.0, 1)
        for name in sorted(os.listdir(root))
    }


def catalog_counts(root):
    path = os.path.join(root, "catalog.sqlite")
    if not os.path.exists(path):
        return {}
    queries = {
        "documents": "select count(*) from document",
        "chunks": "select count(*) from chunk",
        "links": "select count(*) from link",
        "links_resolved": "select count(*) from link where dst_doc_id is not null",
    }
    connection = sqlite3.connect(path)
    try:
        return {name: connection.execute(sql).fetchone()[0] for name, sql in queries.items()}
    finally:
        connection.close()


def main():
    specs = json.load(open(sys.argv[1], encoding="utf-8"))
    root = sys.argv[2]
    rows = [measure(spec) for spec in specs]
    judged = [r for r in rows if r["grade"] != "unjudged"]
    report = {
        "generated_at": time.strftime("%Y-%m-%d %H:%M:%S"),
        "label": LABEL,
        "host": HOST,
        "n_queries": len(rows),
        "repeats": REPEATS,
        "latency": {
            "wall_p50_ms": percentile([r["wall_p50_ms"] for r in rows], 0.5),
            "wall_p95_ms": percentile([r["wall_p50_ms"] for r in rows], 0.95),
            "wall_p99_ms": percentile([r["wall_p50_ms"] for r in rows], 0.99),
            "wall_max_ms": round(max(r["wall_max_ms"] for r in rows), 2),
            "cold_p50_ms": percentile([r["cold_ms"] for r in rows], 0.5),
            "cold_p95_ms": percentile([r["cold_ms"] for r in rows], 0.95),
            "server_p50_ms": percentile([r["server_ms"] for r in rows], 0.5),
            "server_p95_ms": percentile([r["server_ms"] for r in rows], 0.95),
        },
        "stage_mean_ms": stage_totals(rows),
        "grades": tally(rows, "grade"),
        "judged": len(judged),
        "accuracy": round(100.0 * sum(1 for r in judged if r["grade"] == "pass") / max(1, len(judged)), 1),
        "zero_hit_queries": sum(1 for r in rows if r["n_hits"] == 0),
        "corrected_queries": sum(1 for r in rows if r["correction"] not in (None, "None")),
        "categories": by_category(rows),
        "disk_mb": disk(root),
        "catalog": catalog_counts(root),
        "rows": rows,
    }
    json.dump(report, open(sys.argv[3], "w", encoding="utf-8"), ensure_ascii=False, indent=2)
    print(json.dumps({k: v for k, v in report.items() if k != "rows"}, ensure_ascii=False, indent=2))


main()
