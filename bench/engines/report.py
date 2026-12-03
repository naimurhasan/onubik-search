import argparse
import json
import os

import charts

ORDER = ["tantivy", "elasticsearch", "solr", "meilisearch", "typesense"]
PALETTE = {
    "tantivy": "#4f7cff",
    "elasticsearch": "#e2a33c",
    "solr": "#8b5cf6",
    "meilisearch": "#e2574c",
    "typesense": "#2fa37c",
}

CSS = """
.viz{--s1:#2a78d6;--s2:#eb6834;--s3:#1baf7a;--s4:#eda100;margin:0 0 6px}
@media (prefers-color-scheme:dark){:root:not([data-theme=light]) .viz{--s1:#3987e5;--s2:#d95926;--s3:#199e70;--s4:#c98500}}
:root[data-theme=dark] .viz{--s1:#3987e5;--s2:#d95926;--s3:#199e70;--s4:#c98500}
.viz text{font:12px ui-sans-serif,-apple-system,Segoe UI,sans-serif}
.viz .lbl{fill:var(--fg)}
.viz .val{fill:var(--muted);font-variant-numeric:tabular-nums}
.viz .val.sm{font-size:11px}
.viz g rect{stroke:var(--panel);stroke-width:2}
.legend{display:flex;flex-wrap:wrap;gap:14px;margin:2px 0 14px;color:var(--muted);font-size:12px}
.key{display:inline-flex;align-items:center;gap:6px}
.key i{width:11px;height:11px;border-radius:3px;display:inline-block}
.chart{background:var(--panel);border:1px solid var(--line);border-radius:10px;padding:12px 14px;margin-bottom:14px}
.chart h3{margin:0 0 2px;font-size:14px}
.chart p{margin:0 0 8px;color:var(--muted);font-size:12.5px}

:root{--bg:#ffffff;--fg:#14161a;--muted:#5c6470;--line:#e3e6ea;--panel:#f7f8fa}
:root:not([data-theme=light]) @media (prefers-color-scheme:dark){}
@media (prefers-color-scheme:dark){:root:not([data-theme=light]){--bg:#101216;--fg:#e8eaee;--muted:#9aa3b0;--line:#262b33;--panel:#171a20}}
*{box-sizing:border-box}
body{margin:0;padding:24px 16px 72px;background:var(--bg);color:var(--fg);
font:15px/1.55 ui-sans-serif,-apple-system,Segoe UI,Roboto,sans-serif}
main{max-width:1060px;margin:0 auto}
h1{font-size:26px;margin:0 0 4px}
h2{font-size:18px;margin:38px 0 10px;padding-bottom:6px;border-bottom:1px solid var(--line)}
p.sub{color:var(--muted);margin:0 0 6px}
table{width:100%;border-collapse:collapse;font-variant-numeric:tabular-nums;font-size:14px}
th,td{padding:7px 10px;border-bottom:1px solid var(--line);text-align:right;white-space:nowrap}
th:first-child,td:first-child{text-align:left}
thead th{color:var(--muted);font-weight:600;font-size:12px;letter-spacing:.04em;text-transform:uppercase}
.wrap{overflow-x:auto;background:var(--panel);border:1px solid var(--line);border-radius:10px;padding:4px 8px}
.bar{height:11px;border-radius:3px;display:inline-block;vertical-align:middle}
.cell{display:flex;gap:8px;align-items:center;justify-content:flex-end}
.err{color:#e2574c}
.note{color:var(--muted);font-size:13px;margin-top:8px}
"""


def load(dirpath):
    out = {}
    for name in ORDER:
        path = os.path.join(dirpath, f"{name}.json")
        if os.path.exists(path):
            with open(path, "r", encoding="utf-8") as fh:
                out[name] = json.load(fh)
    return out


def bar(value, peak, colour, text):
    width = 0 if not peak else max(1, round(190 * value / peak))
    return f'<div class="cell"><span>{text}</span><span class="bar" style="width:{width}px;background:{colour}"></span></div>'


def table(head, rows):
    cols = "".join(f"<th>{h}</th>" for h in head)
    body = "".join("<tr>" + "".join(f"<td>{c}</td>" for c in r) + "</tr>" for r in rows)
    return f'<div class="wrap"><table><thead><tr>{cols}</tr></thead><tbody>{body}</tbody></table></div>'


def ms(v):
    return f"{v:,.1f}"


def gb(v):
    return f"{v / 1_073_741_824:.2f}"


def section(title, sub, html):
    return f"<h2>{title}</h2><p class='sub'>{sub}</p>{html}"




def summary_table(ok):
    rows = []
    for name, result in ok.items():
        s = result["summary"]
        rows.append((
            name,
            f"{s['ingest_s'] / 60:,.1f} min",
            f"{s['docs_per_s']:,.0f}",
            f"{s['index_bytes'] / (1 << 20):,.0f} MB",
            f"{s['cold']['p50']:,.1f} ms",
            f"{s['cold']['p90']:,.1f} ms",
            f"{s['warm']['p50']:,.1f} ms",
            f"{s['serving_rss'] / (1 << 20):,.0f} MB",
            f"{s['qps'].get('1', 0):,.0f}",
            f"{s['qps'].get('8', 0):,.0f}",
            f"{s['exact_top1'] * 100:.0f}%",
        ))
    head = ["engine", "ingest", "docs/s", "index", "cold p50", "cold p90", "warm p50", "RSS", "qps @1", "qps @8", "top-1"]
    return section(
        "At a glance",
        "One row per engine, every headline number from the 100,000-document run.",
        table(head, rows),
    )


def chart(title, note, body, series=None):
    key = charts.legend(series) if series else ""
    return f'<div class="chart"><h3>{title}</h3><p>{note}</p>{key}<div class="viz">{body}</div></div>'


def chart_section(ok):
    names = list(ok)
    def value(name, path, scale=1.0):
        node = ok[name]["summary"]
        for part in path.split("."):
            node = node[part]
        return node / scale

    parts = []
    parts.append(chart(
        "Ingestion speed",
        "Documents written per second, higher is better.",
        charts.bars([(n, value(n, "docs_per_s")) for n in names], lambda v: f"{v:,.0f} docs/s"),
    ))
    parts.append(chart(
        "Ingestion wall clock",
        "Time to index all 100,000 documents, lower is better.",
        charts.bars([(n, value(n, "ingest_s") / 60) for n in names], lambda v: f"{v:,.1f} min"),
    ))
    parts.append(chart(
        "Index size on disk",
        "What each engine left on the HDD. Elasticsearch and Meilisearch also store the document body; Tantivy and Solr do not.",
        charts.bars([(n, value(n, "index_bytes", 1 << 20)) for n in names], lambda v: f"{v:,.0f} MB"),
    ))
    cold = [("p50", [value(n, "cold.p50") for n in names]),
            ("p90", [value(n, "cold.p90") for n in names]),
            ("p99", [value(n, "cold.p99") for n in names])]
    parts.append(chart(
        "Cold search latency",
        "Nothing in any cache: container stopped, page cache dropped, standby list emptied and verified.",
        charts.grouped(names, cold, lambda v: f"{v:,.0f} ms"), cold,
    ))
    warm = [("p50", [value(n, "warm.p50") for n in names]),
            ("p90", [value(n, "warm.p90") for n in names]),
            ("p99", [value(n, "warm.p99") for n in names])]
    parts.append(chart(
        "Warm search latency",
        "The same queries once the cache has filled.",
        charts.grouped(names, warm, lambda v: f"{v:,.1f} ms"), warm,
    ))
    langs = sorted({l for n in names for l in ok[n]["summary"]["cold_by_lang"]})
    lang_series = [(f"{l} cold p50", [ok[n]["summary"]["cold_by_lang"].get(l, {}).get("p50", 0) for n in names]) for l in langs]
    parts.append(chart(
        "Bangla against English",
        "Cold median per language, same number of queries each.",
        charts.grouped(names, lang_series, lambda v: f"{v:,.0f} ms"), lang_series,
    ))
    levels = sorted({int(k) for n in names for k in ok[n]["summary"]["qps"]})
    qps = [(f"{l} client{'s' if l > 1 else ''}", [ok[n]["summary"]["qps"].get(str(l), 0) for n in names]) for l in levels]
    parts.append(chart(
        "Throughput against concurrency",
        "Queries served per second on a warm cache as clients are added.",
        charts.grouped(names, qps, lambda v: f"{v:,.0f}"), qps,
    ))
    mem = [("serving", [value(n, "serving_rss", 1 << 20) for n in names]),
           ("ingest peak", [value(n, "ingest_rss_peak", 1 << 20) for n in names])]
    parts.append(chart(
        "Memory held",
        "Resident set size. The mmap engines leave their index in the page cache, which is not counted here; the JVM engines hold a heap.",
        charts.grouped(names, mem, lambda v: f"{v:,.0f} MB"), mem,
    ))
    parts.append(chart(
        "Cold start",
        "From container start to answering the first query.",
        charts.bars([(n, value(n, "startup_ms") / 1000) for n in names], lambda v: f"{v:,.1f} s"),
    ))
    return "<h2>Every measurement, as bars</h2>" + "".join(parts)


def build(results, corpus_docs):
    ok = {k: v for k, v in results.items() if "summary" in v}
    bad = {k: v for k, v in results.items() if "summary" not in v}
    parts = [summary_table(ok), chart_section(ok)]

    peak = max((s["summary"]["ingest_s"] for s in ok.values()), default=1)
    rows = [
        (
            k,
            bar(v["summary"]["ingest_s"], peak, PALETTE[k], f"{v['summary']['ingest_s'] / 60:.1f} min"),
            f"{v['summary']['docs_per_s']:,.0f}",
            gb(v["summary"]["index_bytes"]),
            f"{v['summary']['index_bytes'] / max(1, v['summary']['docs']):,.0f}",
            gb(v["summary"]["ingest_rss_peak"]),
        )
        for k, v in ok.items()
    ]
    parts.append(section(
        "1 · Ingestion on the HDD",
        f"{corpus_docs:,} documents, identical JSONL, batch of 500, one shard, merged to a single segment.",
        table(["engine", "wall clock", "docs/s", "index GB", "bytes/doc", "peak RSS GB"], rows),
    ))

    peak = max((v["summary"]["cold"]["p50"] for v in ok.values()), default=1)
    rows = [
        (
            k,
            bar(v["summary"]["cold"]["p50"], peak, PALETTE[k], ms(v["summary"]["cold"]["p50"])),
            ms(v["summary"]["cold"]["p90"]),
            ms(v["summary"]["cold"]["p99"]),
            ms(v["summary"]["cold"]["max"]),
            f"{v['summary']['startup_ms'] / 1000:.1f} s",
        )
        for k, v in ok.items()
    ]
    parts.append(section(
        "2 · Cold search — nothing in any cache",
        "Container stopped, WSL page cache dropped, RAMMap -Et verified below 500 MB standby, container restarted.",
        table(["engine", "p50 ms", "p90 ms", "p99 ms", "max ms", "startup"], rows),
    ))

    peak = max((v["summary"]["warm"]["p50"] for v in ok.values()), default=1)
    rows = [
        (
            k,
            bar(v["summary"]["warm"]["p50"], peak, PALETTE[k], ms(v["summary"]["warm"]["p50"])),
            ms(v["summary"]["warm"]["p90"]),
            ms(v["summary"]["warm"]["p99"]),
            f"{v['summary']['cold']['p50'] / max(0.001, v['summary']['warm']['p50']):,.0f}×",
            gb(v["summary"]["serving_rss"]),
        )
        for k, v in ok.items()
    ]
    parts.append(section(
        "3 · Warm search, and the penalty the disk imposes",
        "Same queries repeated once the cache has filled. The ratio column is the cost of a cold HDD read.",
        table(["engine", "p50 ms", "p90 ms", "p99 ms", "cold ÷ warm", "serving RSS GB"], rows),
    ))

    langs = sorted({l for v in ok.values() for l in v["summary"]["cold_by_lang"]})
    head = ["engine"] + [f"cold {l} p50" for l in langs] + [f"warm {l} p50" for l in langs]
    rows = [
        (k, *[ms(v["summary"]["cold_by_lang"].get(l, {}).get("p50", 0)) for l in langs],
         *[ms(v["summary"]["warm_by_lang"].get(l, {}).get("p50", 0)) for l in langs])
        for k, v in ok.items()
    ]
    parts.append(section("4 · Bangla against English", "Same number of queries per language, drawn from the titles of the indexed documents.", table(head, rows)))

    levels = sorted({int(l) for v in ok.values() for l in v["summary"]["qps"]})
    head = ["engine"] + [f"{l} client{'s' if l > 1 else ''}" for l in levels]
    rows = [(k, *[f"{v['summary']['qps'].get(str(l), 0):,.0f}" for l in levels]) for k, v in ok.items()]
    parts.append(section("5 · Throughput, queries per second", "Warm cache, fixed query set, rising client concurrency.", table(head, rows)))

    rows = [
        (k, f"{v['summary']['exact_top1'] * 100:.1f}%", f"{v['summary']['zero_hit'] * 100:.1f}%")
        for k, v in ok.items()
    ]
    parts.append(section(
        "6 · Did it find the right document",
        "Every query is a real title or a prefix of one, so the matching document exists. Exact top-1 means that document ranked first.",
        table(["engine", "exact top-1", "no result at all"], rows),
    ))

    if bad:
        rows = [(k, f"<span class='err'>{v.get('error', 'unknown')}</span>") for k, v in bad.items()]
        parts.append(section("7 · Engines that did not complete", "Recorded rather than retried, because failing on this hardware is itself a result.", table(["engine", "failure"], rows)))

    return "".join(parts)


def render(results, corpus_docs, title):
    return f"""<!doctype html>
<html lang="en"><head><meta charset="utf-8">
<meta name="viewport" content="width=device-width,initial-scale=1">
<title>{title}</title><style>{CSS}</style></head>
<body><main><h1>{title}</h1>
<p class="sub">Five engines, one corpus, one Toshiba 7200 rpm HDD. Docker storage relocated to the
spinning disk; 8 cores, 4 GB per container.</p>
{build(results, corpus_docs)}
</main></body></html>"""


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--data", required=True)
    ap.add_argument("--out", required=True)
    ap.add_argument("--docs", type=int, default=0)
    ap.add_argument("--title", default="Search engines on a spinning disk")
    args = ap.parse_args()
    results = load(args.data)
    docs = args.docs or max((v.get("summary", {}).get("docs", 0) for v in results.values()), default=0)
    with open(args.out, "w", encoding="utf-8") as fh:
        fh.write(render(results, docs, args.title))
    print(args.out)


if __name__ == "__main__":
    main()
