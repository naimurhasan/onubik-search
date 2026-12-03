import argparse
import concurrent.futures
import json
import os
import traceback
import sys
import time

HERE = os.path.dirname(os.path.abspath(__file__))
if HERE not in sys.path:
    sys.path.insert(0, HERE)

import adapters
import cachedrop
import corpus
import dockerctl
import metrics
import queries as queryset

COMPOSE = os.path.join(HERE, "compose.yml")
BATCH = int(os.environ.get("ONUBIK_BATCH", "500"))


def container(engine):
    return f"engines-{engine.SERVICE}-1"


def start(engine):
    dockerctl.up(COMPOSE, engine.SERVICE)
    begin = time.perf_counter()
    engine.ready()
    return (time.perf_counter() - begin) * 1000.0


def ingest(engine, corpus_path, limit, rss):
    if getattr(engine, "OFFLINE_INGEST", False):
        return ingest_offline(engine, corpus_path, limit)
    engine.setup()
    sent = 0
    begin = time.perf_counter()
    for n, batch in enumerate(corpus.batches(corpus_path, BATCH, limit)):
        sent += engine.index(batch)
        if n % 20 == 0:
            rss.append(dockerctl.sample_rss(container(engine)))
    index_s = time.perf_counter() - begin
    engine.commit()
    total_s = time.perf_counter() - begin
    rss.append(dockerctl.sample_rss(container(engine)))
    return {"docs": sent, "index_s": index_s, "total_s": total_s}


def ingest_offline(engine, corpus_path, limit):
    args = [
        "docker", "compose", "-f", COMPOSE, "run", "--rm", "-T",
        engine.SERVICE, "ingest", "/corpus/" + os.path.basename(corpus_path),
    ]
    if limit:
        args.append(str(limit))
    begin = time.perf_counter()
    out = dockerctl.run(args, timeout=86400)
    total_s = time.perf_counter() - begin
    docs = int(out.strip().splitlines()[-1])
    return {"docs": docs, "index_s": total_s, "total_s": total_s}


def sweep(engine, qs, limit=10):
    rows = []
    for item in qs:
        ms, hits = engine.search(item["q"], limit)
        rows.append({
            "q": item["q"], "lang": item["lang"], "kind": item["kind"],
            "ms": ms, "hits": len(hits),
            "top1": hits[0] if hits else "",
            "exact": bool(hits) and hits[0].strip().lower() == item["q"].strip().lower(),
        })
    return rows


def cold_sweep(engine, qs, limit=10):
    dockerctl.stop(COMPOSE, engine.SERVICE)
    before, after = cachedrop.empty()
    startup_ms = start(engine)
    rows = sweep(engine, qs, limit)
    return {
        "standby_before": before, "standby_after": after,
        "standby_end": cachedrop.standby_bytes(),
        "startup_ms": startup_ms, "rows": rows,
    }


def concurrency(engine, qs, levels, limit=10):
    out = {}
    for level in levels:
        begin = time.perf_counter()
        with concurrent.futures.ThreadPoolExecutor(max_workers=level) as pool:
            results = list(pool.map(lambda i: engine.search(i["q"], limit)[0], qs))
        elapsed = time.perf_counter() - begin
        out[str(level)] = {
            "latency": metrics.latency(results),
            "qps": metrics.throughput(len(qs), elapsed),
        }
    return out


def measure(engine, corpus_path, limit, qs, conc_qs, levels):
    rss = []
    result = {"engine": engine.NAME, "corpus_docs": limit or corpus.count(corpus_path)}
    result["first_start_ms"] = start(engine) if not getattr(engine, "OFFLINE_INGEST", False) else 0.0
    result["ingest"] = ingest(engine, corpus_path, limit, rss)
    result["ingest_rss_peak"] = max(rss) if rss else 0
    if getattr(engine, "OFFLINE_INGEST", False):
        start(engine)
    result["index_bytes"] = dockerctl.volume_bytes(engine.VOLUME)
    result["warm"] = {"rows": sweep(engine, qs)}
    result["cold"] = cold_sweep(engine, qs)
    result["warm_after_cold"] = {"rows": sweep(engine, qs)}
    result["concurrency"] = concurrency(engine, conc_qs, levels)
    result["serving_rss"] = dockerctl.sample_rss(container(engine))
    return result


def exact_rate(rows):
    titles = [r for r in rows if r["kind"] == "title"]
    return sum(1 for r in titles if r["exact"]) / max(1, len(titles))


def summarise(result):
    cold = [r["ms"] for r in result["cold"]["rows"]]
    warm = [r["ms"] for r in result["warm_after_cold"]["rows"]]
    rows = result["warm_after_cold"]["rows"]
    return {
        "engine": result["engine"],
        "docs": result["ingest"]["docs"],
        "ingest_s": result["ingest"]["total_s"],
        "docs_per_s": metrics.throughput(result["ingest"]["docs"], result["ingest"]["total_s"]),
        "index_bytes": result["index_bytes"],
        "cold": metrics.latency(cold),
        "warm": metrics.latency(warm),
        "cold_by_lang": metrics.by_key(result["cold"]["rows"], "lang"),
        "warm_by_lang": metrics.by_key(rows, "lang"),
        "exact_top1": exact_rate(rows),
        "zero_hit": sum(1 for r in rows if r["hits"] == 0) / max(1, len(rows)),
        "startup_ms": result["cold"]["startup_ms"],
        "ingest_rss_peak": result["ingest_rss_peak"],
        "serving_rss": result["serving_rss"],
        "qps": {k: v["qps"] for k, v in result["concurrency"].items()},
    }


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--corpus", required=True)
    ap.add_argument("--queries", required=True)
    ap.add_argument("--out", required=True)
    ap.add_argument("--engines", default="tantivy,elasticsearch,solr,meilisearch,typesense")
    ap.add_argument("--limit", type=int, default=None)
    ap.add_argument("--cold-queries", type=int, default=200)
    ap.add_argument("--conc-queries", type=int, default=300)
    ap.add_argument("--levels", default="1,2,4,8")
    ap.add_argument("--keep", action="store_true")
    args = ap.parse_args()

    os.makedirs(args.out, exist_ok=True)
    qs = queryset.load(args.queries)
    levels = [int(v) for v in args.levels.split(",")]
    cold_qs = qs[: args.cold_queries]
    conc_qs = qs[args.cold_queries : args.cold_queries + args.conc_queries]

    for engine in adapters.pick(args.engines.split(",")):
        print(f"== {engine.NAME}", flush=True)
        try:
            result = measure(engine, args.corpus, args.limit, cold_qs, conc_qs, levels)
            result["summary"] = summarise(result)
        except Exception as exc:
            result = {
                "engine": engine.NAME,
                "error": f"{type(exc).__name__}: {exc}",
                "traceback": traceback.format_exc(),
            }
            print(f"!! {engine.NAME}: {result['error']}", flush=True)
        path = os.path.join(args.out, f"{engine.NAME}.json")
        with open(path, "w", encoding="utf-8") as fh:
            json.dump(result, fh, ensure_ascii=False)
        print(f"-> {path}", flush=True)
        if not args.keep:
            dockerctl.stop(COMPOSE, engine.SERVICE)


if __name__ == "__main__":
    main()
