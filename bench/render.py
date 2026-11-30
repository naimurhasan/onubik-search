import html
import json
import sys

GRADES = [
    ("pass", "correct top-1", "var(--good)"),
    ("near", "correct in top-5", "var(--warning)"),
    ("fail", "wrong or empty", "var(--critical)"),
    ("unjudged", "no ground truth", "var(--muted-fill)"),
]

CATEGORY_ORDER = ["easy-bn", "complex-bn", "banglish", "misspelled-bn", "english", "mixed", "nonsense"]

CATEGORY_NOTE = {
    "easy-bn": "single Bangla entity",
    "complex-bn": "phrases, operators, multi-word",
    "banglish": "Latin-typed Bangla",
    "misspelled-bn": "Bangla typos",
    "english": "English queries",
    "mixed": "digits and mixed script",
    "nonsense": "should return nothing",
}


def esc(value):
    return html.escape(str(value))


def bar_row(label, value, scale, suffix, note=""):
    width = 0 if scale <= 0 else max(0.4, 100.0 * value / scale)
    return f"""<div class="row">
<div class="row-label">{esc(label)}<span class="note">{esc(note)}</span></div>
<div class="track"><div class="fill" style="width:{width:.2f}%" title="{esc(label)}: {value}{suffix}"></div></div>
<div class="row-value">{value}{suffix}</div>
</div>"""


def stacked_row(name, grades, total):
    segments = []
    for key, _, color in GRADES:
        count = grades.get(key, 0)
        if not count:
            continue
        share = 100.0 * count / total
        segments.append(
            f'<span class="seg seg-{key}" style="flex:{count};background:{color}" '
            f'title="{esc(name)} — {esc(key)}: {count} of {total}">'
            f'<i>{count}</i></span>'
        )
    return f"""<div class="row">
<div class="row-label">{esc(name)}<span class="note">{esc(CATEGORY_NOTE.get(name, ""))}</span></div>
<div class="stack">{"".join(segments)}</div>
<div class="row-value">{total}</div>
</div>"""


def legend():
    items = "".join(
        f'<span class="key"><i style="background:{color}"></i>{esc(key)} — {esc(note)}</span>'
        for key, note, color in GRADES
    )
    return f'<div class="legend">{items}</div>'


def tile(value, unit, label, note):
    return f"""<div class="tile">
<div class="tile-value">{esc(value)}<span class="unit">{esc(unit)}</span></div>
<div class="tile-label">{esc(label)}</div>
<div class="tile-note">{esc(note)}</div>
</div>"""


def histogram(rows):
    edges = [0, 2, 4, 6, 8, 10, 12, 15, 20, 30, 10 ** 9]
    names = ["0–2", "2–4", "4–6", "6–8", "8–10", "10–12", "12–15", "15–20", "20–30", "30+"]
    counts = [0] * len(names)
    for row in rows:
        for i in range(len(names)):
            if edges[i] <= row["wall_p50_ms"] < edges[i + 1]:
                counts[i] += 1
                break
    peak = max(counts) or 1
    bars = "".join(
        f'<div class="col"><div class="col-track">'
        f'<div class="col-fill" style="height:{100.0 * c / peak:.1f}%" title="{esc(n)} ms: {c} queries"></div>'
        f'</div><div class="col-value">{c or ""}</div><div class="col-label">{esc(n)}</div></div>'
        for n, c in zip(names, counts)
    )
    return f'<div class="hist">{bars}</div>'


def failure_table(rows):
    bad = [r for r in rows if r["grade"] in ("fail", "near")]
    body = "".join(
        f"<tr><td><span class=\"pill pill-{esc(r['grade'])}\">{esc(r['grade'])}</span></td>"
        f"<td class=\"mono\">{esc(r['category'])}</td><td>{esc(r['query'])}</td>"
        f"<td>{esc(r['effective_query'])}</td><td>{esc(r['top1'] or '—')}</td>"
        f"<td>{esc(r['expect'] or '—')}</td><td class=\"num\">{r['n_hits']}</td></tr>"
        for r in bad
    )
    return f"""<table>
<thead><tr><th>grade</th><th>category</th><th>query</th><th>searched as</th><th>top result</th><th>expected</th><th>hits</th></tr></thead>
<tbody>{body}</tbody></table>"""


def full_table(rows):
    body = "".join(
        f"<tr><td><span class=\"pill pill-{esc(r['grade'])}\">{esc(r['grade'])}</span></td>"
        f"<td class=\"mono\">{esc(r['category'])}</td><td>{esc(r['query'])}</td>"
        f"<td>{esc(r['effective_query'])}</td><td>{esc(r['top1'] or '—')}</td>"
        f"<td class=\"num\">{r['n_hits']}</td><td class=\"num\">{r['wall_p50_ms']}</td>"
        f"<td class=\"num\">{r['server_ms']}</td><td class=\"num\">{r['cold_ms']}</td></tr>"
        for r in rows
    )
    return f"""<table>
<thead><tr><th>grade</th><th>category</th><th>query</th><th>searched as</th><th>top result</th><th>hits</th><th>p50 ms</th><th>server ms</th><th>first ms</th></tr></thead>
<tbody>{body}</tbody></table>"""


def render(report):
    latency = report["latency"]
    stages = report["stage_mean_ms"]
    cats = report["categories"]
    disk = report["disk_mb"]
    catalog = report["catalog"]
    order = [c for c in CATEGORY_ORDER if c in cats]

    tiles = "".join([
        tile(report["n_queries"], "", "queries run", f"{report['repeats']} repeats each"),
        tile(report["accuracy"], "%", "correct top-1", f"of {report['judged']} with expected answers"),
        tile(latency["wall_p50_ms"], "ms", "p50 end-to-end", "HTTP client to client"),
        tile(latency["wall_p95_ms"], "ms", "p95 end-to-end", f"p99 {latency['wall_p99_ms']} ms"),
        tile(latency["server_p50_ms"], "ms", "p50 in the engine", "excludes HTTP overhead"),
    ])

    served = disk.get("index", 0) + disk.get("packs", 0) + disk.get("fst", 0)
    corpus_tiles = "".join([
        tile(f"{catalog.get('documents', 0):,}", "", "documents", "Bangla Wikipedia"),
        tile(f"{catalog.get('chunks', 0):,}", "", "chunks", f"{catalog.get('chunks', 0) / max(1, catalog.get('documents', 1)):.1f} per document"),
        tile(f"{catalog.get('links', 0):,}", "", "links", f"{catalog.get('links_resolved', 0):,} resolved internally"),
        tile(f"{served:,.0f}", "MB", "query path on disk", "index + packs + dictionaries"),
        tile(f"{disk.get('catalog.sqlite', 0) / 1024:.1f}", "GB", "catalog", "not touched while searching"),
    ])

    grade_rows = "".join(stacked_row(name, cats[name]["grades"], cats[name]["n"]) for name in order)
    lat_scale = max(cats[name]["p95_ms"] for name in order)
    lat_rows = "".join(
        bar_row(name, cats[name]["p50_ms"], lat_scale, " ms", f"p95 {cats[name]['p95_ms']} ms")
        for name in order
    )
    stage_scale = max(stages.values())
    stage_rows = "".join(bar_row(k, v, stage_scale, " ms") for k, v in stages.items())
    disk_scale = max(disk.values())
    disk_rows = "".join(
        bar_row(k, v, disk_scale, " MB")
        for k, v in sorted(disk.items(), key=lambda kv: -kv[1])
        if v > 0
    )

    return f"""<!doctype html>
<html lang="en"><head><meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<title>{esc(report.get("label") or "Onubik Benchmark")}</title>
<style>
:root{{
  color-scheme:light;
  --plane:#f9f9f7; --surface:#fcfcfb;
  --ink:#0b0b0b; --ink-2:#52514e; --muted:#898781;
  --line:#e1e0d9; --axis:#c3c2b7; --ring:rgba(11,11,11,0.10);
  --series:#2a78d6; --series-soft:#9ec5f4;
  --good:#0ca30c; --warning:#fab219; --critical:#d03b3b; --muted-fill:#c3c2b7;
}}
@media (prefers-color-scheme:dark){{:root:where(:not([data-theme=light])){{
  color-scheme:dark;
  --plane:#0d0d0d; --surface:#1a1a19;
  --ink:#f0efec; --ink-2:#c3c2b7; --muted:#898781;
  --line:#2c2c2a; --axis:#383835; --ring:rgba(255,255,255,0.10);
  --series:#3987e5; --series-soft:#1c5cab; --muted-fill:#52514e;
}}}}
:root[data-theme=dark]{{
  color-scheme:dark;
  --plane:#0d0d0d; --surface:#1a1a19;
  --ink:#f0efec; --ink-2:#c3c2b7; --muted:#898781;
  --line:#2c2c2a; --axis:#383835; --ring:rgba(255,255,255,0.10);
  --series:#3987e5; --series-soft:#1c5cab; --muted-fill:#52514e;
}}
*{{box-sizing:border-box}}
body{{margin:0;background:var(--plane);color:var(--ink);
  font:15px/1.55 system-ui,-apple-system,"Segoe UI",sans-serif}}
.wrap{{max-width:1040px;margin:0 auto;padding:40px 16px 80px}}
h1{{font-size:28px;margin:0 0 6px;letter-spacing:-0.01em}}
h2{{font-size:17px;margin:0 0 4px;letter-spacing:-0.005em}}
.sub{{color:var(--ink-2);margin:0 0 32px}}
section{{background:var(--surface);border:1px solid var(--ring);border-radius:12px;
  padding:20px;margin:0 0 20px}}
.hint{{color:var(--muted);font-size:13px;margin:0 0 18px}}
.tiles{{display:grid;grid-template-columns:repeat(auto-fit,minmax(150px,1fr));gap:12px;margin:0 0 20px}}
.tile{{background:var(--surface);border:1px solid var(--ring);border-radius:12px;padding:14px 16px}}
.tile-value{{font-size:26px;font-weight:600;letter-spacing:-0.02em;line-height:1.1}}
.unit{{font-size:14px;font-weight:500;color:var(--ink-2);margin-left:3px}}
.tile-label{{font-size:13px;color:var(--ink-2);margin-top:4px}}
.tile-note{{font-size:12px;color:var(--muted);margin-top:2px}}
.row{{display:grid;grid-template-columns:minmax(120px,190px) 1fr 76px;
  align-items:center;gap:12px;padding:5px 0}}
.row-label{{font-size:13px;display:flex;flex-direction:column}}
.note{{color:var(--muted);font-size:11px}}
.track{{height:14px;background:var(--line);border-radius:4px;overflow:hidden}}
.fill{{height:100%;background:var(--series);border-radius:0 4px 4px 0;transition:opacity .12s}}
.fill:hover{{opacity:.75}}
.row-value{{font-size:13px;color:var(--ink-2);text-align:right;
  font-variant-numeric:tabular-nums}}
.stack{{display:flex;height:18px;gap:2px}}
.seg{{display:flex;align-items:center;justify-content:center;min-width:16px;
  border-radius:3px;transition:opacity .12s}}
.seg:hover{{opacity:.78}}
.seg i{{font-style:normal;font-size:11px;font-weight:600;color:#fff}}
.seg-near i,.seg-unjudged i{{color:#0b0b0b}}
.legend{{display:flex;flex-wrap:wrap;gap:14px;margin:14px 0 0;
  font-size:12px;color:var(--ink-2)}}
.key{{display:flex;align-items:center;gap:6px}}
.key i{{width:10px;height:10px;border-radius:3px;display:inline-block}}
.hist{{display:flex;align-items:flex-end;gap:6px;height:190px;margin-top:8px}}
.col{{flex:1;display:flex;flex-direction:column;justify-content:flex-end;height:100%}}
.col-track{{flex:1;display:flex;align-items:flex-end}}
.col-fill{{width:100%;background:var(--series);border-radius:4px 4px 0 0;transition:opacity .12s}}
.col-fill:hover{{opacity:.75}}
.col-value{{font-size:11px;color:var(--ink-2);text-align:center;height:16px;
  font-variant-numeric:tabular-nums}}
.col-label{{font-size:10px;color:var(--muted);text-align:center;
  border-top:1px solid var(--axis);padding-top:4px;margin-top:2px}}
table{{width:100%;border-collapse:collapse;font-size:13px}}
th{{text-align:left;font-weight:600;color:var(--ink-2);font-size:11px;
  text-transform:uppercase;letter-spacing:.04em;
  padding:6px 8px;border-bottom:1px solid var(--axis)}}
td{{padding:7px 8px;border-bottom:1px solid var(--line);vertical-align:top}}
td.num{{text-align:right;font-variant-numeric:tabular-nums}}
td.mono{{color:var(--muted);font-size:12px}}
.pill{{display:inline-block;font-size:11px;font-weight:600;
  padding:1px 7px;border-radius:999px;color:#fff}}
.pill-fail{{background:var(--critical)}}
.pill-near{{background:var(--warning);color:#0b0b0b}}
.pill-pass{{background:var(--good)}}
.pill-unjudged{{background:var(--muted-fill);color:#0b0b0b}}
details{{margin-top:4px}}
summary{{cursor:pointer;font-size:13px;color:var(--series);padding:4px 0}}
.scroll{{overflow-x:auto}}
@media (max-width:640px){{
  .row{{grid-template-columns:minmax(96px,130px) 1fr 62px;gap:8px}}
  .hist{{height:150px}}
}}
</style></head>
<body><div class="wrap">
<h1>{esc(report.get("label") or "Onubik Search — 100-query benchmark")}</h1>
<p class="sub">{esc(report["generated_at"])} · {esc(report.get("host") or "MacBook Air M2, 8 GB RAM")} ·
every query issued {report["repeats"]}× over HTTP, median reported</p>

<div class="tiles">{tiles}</div>

<section>
<h2>Accuracy by query type</h2>
<p class="hint">Graded against an expected top-1 article where one exists.
“unjudged” queries have no single defensible right answer — they are timed, not scored.</p>
{grade_rows}
{legend()}
</section>

<section>
<h2>Latency by query type</h2>
<p class="hint">Median of each query's own median; the note on each row is that category's p95.
Nonsense is fastest because the posting lists are empty.</p>
{lat_rows}
</section>

<section>
<h2>Where the time goes</h2>
<p class="hint">Mean per query across all 100, measured inside the engine.
Snippet generation — decompressing the chunk and scoring sentence windows — costs more than retrieval and ranking combined.</p>
{stage_rows}
</section>

<section>
<h2>Latency distribution</h2>
<p class="hint">Count of queries by end-to-end median, in milliseconds.</p>
{histogram(report["rows"])}
</section>

<section>
<h2>On-disk footprint</h2>
<p class="hint">Only index, packs and fst are read while answering a query —
{served:,.0f} MB, which fits in page cache. The catalog and the raw download are not on the query path.</p>
{disk_rows}
</section>

<div class="tiles">{corpus_tiles}</div>

<section>
<h2>Every query that missed</h2>
<p class="hint">{report["grades"].get("fail", 0)} wrong, {report["grades"].get("near", 0)} correct only inside the top 5.
“searched as” is the query after spelling correction and transliteration.</p>
<div class="scroll">{failure_table(report["rows"])}</div>
</section>

<section>
<h2>All {report["n_queries"]} queries</h2>
<details><summary>Show the full table</summary>
<div class="scroll">{full_table(report["rows"])}</div>
</details>
</section>
</div></body></html>"""


def main():
    report = json.load(open(sys.argv[1], encoding="utf-8"))
    open(sys.argv[2], "w", encoding="utf-8").write(render(report))


main()
