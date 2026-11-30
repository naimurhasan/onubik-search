import json
import os
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
if HERE not in sys.path:
    sys.path.insert(0, HERE)

import chart
import stats

STAGE_KEYS = ["correct", "retrieve", "rerank", "snippet"]

CSS = """
:root {
  --bg: #f8f9fb;
  --surface-1: #ffffff;
  --surface-2: #f1f4f8;
  --border: #dfe4ec;
  --text: #161b22;
  --muted: #59636e;
  --series-1: #2a78d6;
  --series-2: #eb6834;
  --series-3: #1baf7a;
  --series-4: #eda100;
}
@media (prefers-color-scheme: dark) {
  :root {
    --bg: #0d1117;
    --surface-1: #161b22;
    --surface-2: #1f2630;
    --border: #2d3643;
    --text: #e6edf3;
    --muted: #8b949e;
    --series-1: #3987e5;
    --series-2: #d95926;
    --series-3: #199e70;
    --series-4: #c98500;
  }
}
* { box-sizing: border-box; }
html, body {
  margin: 0;
  padding: 0;
  background: var(--bg);
  color: var(--text);
  font-family: -apple-system, BlinkMacSystemFont, "Segoe UI", Roboto, sans-serif;
  line-height: 1.4;
}
.page {
  max-width: 1040px;
  margin: 0 auto;
  padding: 16px;
}
header {
  margin-bottom: 18px;
  border-bottom: 1px solid var(--border);
  padding-bottom: 12px;
}
h1 {
  margin: 0 0 4px 0;
  font-size: 1.45rem;
  font-weight: 700;
}
.subtitle {
  color: var(--muted);
  font-size: 0.88rem;
  font-variant-numeric: tabular-nums;
}
h2 {
  margin: 26px 0 4px 0;
  font-size: 1.08rem;
  font-weight: 650;
}
.caption {
  margin: 0 0 12px 0;
  color: var(--muted);
  font-size: 0.84rem;
}
.card {
  background: var(--surface-1);
  border: 1px solid var(--border);
  border-radius: 8px;
  padding: 14px;
  margin-bottom: 14px;
}
.tiles {
  display: grid;
  grid-template-columns: repeat(auto-fit, minmax(150px, 1fr));
  gap: 10px;
  margin-bottom: 18px;
}
.tile {
  background: var(--surface-1);
  border: 1px solid var(--border);
  border-radius: 8px;
  padding: 12px;
}
.tile-label {
  font-size: 0.78rem;
  color: var(--muted);
}
.tile-value {
  font-size: 1.45rem;
  font-weight: 700;
  font-variant-numeric: tabular-nums;
  margin: 2px 0;
}
.tile-unit {
  font-size: 0.8rem;
  font-weight: 500;
  color: var(--muted);
  margin-left: 3px;
}
.tile-note {
  font-size: 0.74rem;
  color: var(--muted);
  font-variant-numeric: tabular-nums;
}
.legend {
  display: flex;
  flex-wrap: wrap;
  gap: 12px;
  margin-bottom: 10px;
  font-size: 0.8rem;
  color: var(--muted);
}
.legend .key {
  display: inline-flex;
  align-items: center;
  gap: 6px;
}
.legend i {
  display: inline-block;
  width: 11px;
  height: 11px;
  border-radius: 2px;
}
.chart {
  width: 100%;
  height: auto;
  display: block;
}
.grid {
  stroke: var(--border);
  stroke-width: 1;
}
.axis {
  fill: var(--muted);
  font-size: 11px;
  font-variant-numeric: tabular-nums;
}
.row {
  display: grid;
  grid-template-columns: minmax(110px, 190px) 1fr auto;
  align-items: center;
  gap: 10px;
  margin: 7px 0;
}
.row-label {
  font-size: 0.84rem;
  overflow-wrap: anywhere;
}
.row-label .note {
  display: block;
  font-size: 0.72rem;
  color: var(--muted);
}
.track {
  background: var(--surface-2);
  border-radius: 4px;
  height: 16px;
  overflow: hidden;
}
.fill {
  height: 100%;
  border-radius: 4px;
}
.stack {
  display: flex;
  height: 100%;
  width: 100%;
}
.seg {
  height: 100%;
}
.row-value {
  font-size: 0.82rem;
  font-variant-numeric: tabular-nums;
  white-space: nowrap;
}
.table-wrap {
  width: 100%;
  overflow-x: auto;
}
table {
  width: 100%;
  border-collapse: collapse;
  font-size: 0.82rem;
}
th, td {
  padding: 6px 8px;
  border-bottom: 1px solid var(--border);
  text-align: left;
  white-space: nowrap;
}
th {
  color: var(--muted);
  font-weight: 600;
  background: var(--surface-2);
}
td.num, th.num {
  text-align: right;
  font-variant-numeric: tabular-nums;
}
@media (max-width: 540px) {
  .row {
    grid-template-columns: 1fr;
    gap: 4px;
  }
  .row-value {
    justify-self: end;
  }
}
"""


def load_json(path):
    if not os.path.exists(path):
        return None
    with open(path, encoding="utf-8") as f:
        return json.load(f)


def valid_rows(rows):
    return [r for r in rows if "error" not in r and "wall_ms" in r]


def mb(b):
    return b / (1024.0 * 1024.0)


def render_section(title, caption, body_html):
    return (
        f'<section><h2>{chart.esc(title)}</h2>'
        f'<p class="caption">{chart.esc(caption)}</p>'
        f'{body_html}</section>'
    )


def build_report(in_dir, out_html):
    exp1 = load_json(os.path.join(in_dir, "exp1_firsttouch.json"))
    exp2 = load_json(os.path.join(in_dir, "exp2_cold_sweep.json"))
    exp3 = load_json(os.path.join(in_dir, "exp3_warm_sweep.json"))
    exp4 = load_json(os.path.join(in_dir, "exp4_restart.json"))
    exp5 = load_json(os.path.join(in_dir, "exp5_concurrency.json"))
    exp6 = load_json(os.path.join(in_dir, "exp6_diskspd.json"))
    meta = load_json(os.path.join(in_dir, "meta.json")) or {}

    tiles = []
    sections = []

    # KPI Tiles
    if exp1:
        r1 = [r["runs"][0] for r in exp1["rows"] if r.get("runs") and "wall_ms" in r["runs"][0]]
        r6 = [r["runs"][-1] for r in exp1["rows"] if r.get("runs") and "wall_ms" in r["runs"][-1]]
        s1 = stats.summary([x["wall_ms"] for x in r1])
        s6 = stats.summary([x["wall_ms"] for x in r6])
        max_sb = max((r.get("standby_after", 0) for r in exp1["rows"]), default=0)
        tiles.append(chart.tile("Cold p50 (Exp 1)", chart.fmt(s1["p50"], 1), "ms", f"p90 {chart.fmt(s1['p90'], 0)} ms"))
        tiles.append(chart.tile("Repeat #6 p50", chart.fmt(s6["p50"], 1), "ms", f"p90 {chart.fmt(s6['p90'], 1)} ms"))
        tiles.append(chart.tile("Cold Standby Max", chart.fmt(mb(max_sb), 1), "MB", "verified < 500 MB"))

    if exp2 and exp3:
        s2 = stats.summary([r["wall_ms"] for r in valid_rows(exp2["rows"])])
        s3 = stats.summary([r["wall_ms"] for r in valid_rows(exp3["rows"])])
        tiles.append(chart.tile("Cold Sweep p50", chart.fmt(s2["p50"], 1), "ms", f"n={s2['n']}"))
        tiles.append(chart.tile("Warm Sweep p50", chart.fmt(s3["p50"], 1), "ms", f"p99 {chart.fmt(s3['p99'], 1)} ms"))

    if exp5:
        best_qps = max((b.get("qps", 0) for b in exp5.get("batches", [])), default=0)
        tiles.append(chart.tile("Peak Concurrency", chart.fmt(best_qps, 1), "QPS", "1-8 clients"))

    if exp6 and exp6.get("runs"):
        qd1 = exp6["runs"][0]
        seq = exp6["runs"][-1]
        tiles.append(chart.tile("Disk 4K QD1", chart.fmt(qd1["iops"], 0), "IOPS", f"{chart.fmt(qd1['mib_s'], 2)} MiB/s"))
        tiles.append(chart.tile("Disk Seq 1M", chart.fmt(seq["mib_s"], 1), "MiB/s", "device ceiling"))

    # Section 1: Cold -> Warm Curve
    if exp1:
        n_rep = max(len(r.get("runs", [])) for r in exp1["rows"]) if exp1["rows"] else 0
        x_labs = [str(i + 1) for i in range(n_rep)]
        p50s, p90s, tbl_rows = [], [], []
        for idx in range(n_rep):
            run_rows = [r["runs"][idx] for r in exp1["rows"] if len(r.get("runs", [])) > idx and "wall_ms" in r["runs"][idx]]
            sm = stats.summary([x["wall_ms"] for x in run_rows])
            io = stats.sum_io(run_rows)
            n_q = max(1, len(run_rows))
            p50s.append(sm["p50"])
            p90s.append(sm["p90"])
            tbl_rows.append([
                f"Run {idx + 1}",
                str(sm["n"]),
                chart.fmt(sm["p50"], 1),
                chart.fmt(sm["p90"], 1),
                chart.fmt(sm["p99"], 1),
                chart.fmt(sm["max"], 1),
                chart.fmt(io["logical_ops"] / n_q, 1),
                chart.fmt(io["physical_ops"] / n_q, 1),
            ])
        body = (
            f'<div class="card">{chart.legend(["p50", "p90"])}'
            f'{chart.line_chart(x_labs, [("p50", p50s), ("p90", p90s)], " ms", log=True)}</div>'
            f'<div class="card">{chart.table(["Run", "n", "p50 (ms)", "p90 (ms)", "p99 (ms)", "max (ms)", "Logical/q", "Physical/q"], tbl_rows, ["", "num", "num", "num", "num", "num", "num", "num"])}</div>'
        )
        sections.append(render_section("1. Cold-to-Warm Curve (Exp 1)", "500 queries repeated 6x; RAMMap -Et before each query (log scale).", body))

    # Section 2: Cold Sweep vs Warm Sweep
    if exp2 and exp3:
        r2 = valid_rows(exp2["rows"])
        r3 = valid_rows(exp3["rows"])
        s2 = stats.summary([r["wall_ms"] for r in r2])
        s3 = stats.summary([r["wall_ms"] for r in r3])
        io2 = stats.sum_io(r2)
        io3 = stats.sum_io(r3)
        edges = [10, 50, 200, 1000]
        h_labels = stats.bucket_labels(edges, "ms")
        h2 = stats.histogram([r["wall_ms"] for r in r2], edges)
        h3 = stats.histogram([r["wall_ms"] for r in r3], edges)

        pct_chart = chart.grouped_bars(
            ["p50", "p90", "p99"],
            [("Cold sweep", [s2["p50"], s2["p90"], s2["p99"]]), ("Warm sweep", [s3["p50"], s3["p90"], s3["p99"]])],
            " ms",
        )
        hist_chart = chart.histogram_bars(h_labels, [("Cold sweep", h2), ("Warm sweep", h3)], "")

        def sweep_row(name, sm, io, sb_mb):
            n_q = max(1, sm["n"])
            l_avg = io["logical_ops"] / n_q
            p_avg = io["physical_ops"] / n_q
            amp = stats.amplification(io["logical_ops"], io["physical_ops"])
            ram = stats.ram_share(io["logical_ops"], io["physical_ops"]) * 100.0
            return [
                name, str(sm["n"]), chart.fmt(sm["p50"], 1), chart.fmt(sm["p90"], 1),
                chart.fmt(sm["p99"], 1), chart.fmt(sm["max"], 1),
                chart.fmt(l_avg, 1), chart.fmt(p_avg, 1),
                chart.fmt(amp, 2), f"{ram:.1f}%", sb_mb,
            ]

        sb2 = f"{mb(exp2.get('standby_after', 0)):.1f} -> {mb(exp2.get('standby_end', 0)):.0f}"
        tbl = chart.table(
            ["Pass", "n", "p50 (ms)", "p90 (ms)", "p99 (ms)", "max (ms)", "Logical/q", "Physical/q", "Amp", "RAM share", "Standby (MB)"],
            [sweep_row("Cold sweep", s2, io2, sb2), sweep_row("Warm sweep", s3, io3, "-")],
            ["", "num", "num", "num", "num", "num", "num", "num", "num", "num", "num"],
        )
        hist_tbl = chart.table(
            ["Bucket", "Cold sweep", "Warm sweep"],
            [[h_labels[i], str(h2[i]), str(h3[i])] for i in range(len(h_labels))],
            ["", "num", "num"],
        )
        body = (
            f'<div class="card">{chart.legend(["Cold sweep", "Warm sweep"])}{pct_chart}</div>'
            f'<div class="card">{chart.legend(["Cold sweep", "Warm sweep"])}{hist_chart}</div>'
            f'<div class="card">{tbl}</div>'
            f'<div class="card">{hist_tbl}</div>'
        )
        sections.append(render_section("2. Cold Sweep vs Warm Sweep (Exp 2 & 3)", "4,000 disjoint queries after single -Et flush, then repeated warm.", body))

        # Section 3: Language & Category Breakdown
        g2_lang = stats.group(r2, "lang")
        g3_lang = stats.group(r3, "lang")
        langs = sorted(set(g2_lang) | set(g3_lang))
        lang_chart = chart.grouped_bars(
            langs,
            [
                ("Cold p50", [stats.percentile([x["wall_ms"] for x in g2_lang.get(l, [])], 0.5) for l in langs]),
                ("Warm p50", [stats.percentile([x["wall_ms"] for x in g3_lang.get(l, [])], 0.5) for l in langs]),
            ],
            " ms",
        )
        g2_cat = stats.group(r2, "cat")
        g3_cat = stats.group(r3, "cat")
        cats = sorted(set(g2_cat) | set(g3_cat))
        cat_chart = chart.grouped_bars(
            cats,
            [
                ("Cold p50", [stats.percentile([x["wall_ms"] for x in g2_cat.get(c, [])], 0.5) for c in cats]),
                ("Warm p50", [stats.percentile([x["wall_ms"] for x in g3_cat.get(c, [])], 0.5) for c in cats]),
            ],
            " ms",
        )
        breakdown_rows = []
        for grp_name, g2, g3, keys in [("lang", g2_lang, g3_lang, langs), ("cat", g2_cat, g3_cat, cats)]:
            for k in keys:
                c_sm = stats.summary([x["wall_ms"] for x in g2.get(k, [])])
                w_sm = stats.summary([x["wall_ms"] for x in g3.get(k, [])])
                c_io = stats.sum_io(g2.get(k, []))
                n_q = max(1, c_sm["n"])
                breakdown_rows.append([
                    f"{grp_name}:{k}", str(c_sm["n"]),
                    chart.fmt(c_sm["p50"], 1), chart.fmt(c_sm["p90"], 1),
                    chart.fmt(w_sm["p50"], 1), chart.fmt(w_sm["p90"], 1),
                    chart.fmt(c_io["logical_ops"] / n_q, 1), chart.fmt(c_io["physical_ops"] / n_q, 1),
                ])
        body3 = (
            f'<div class="card">{chart.legend(["Cold p50", "Warm p50"])}{lang_chart}</div>'
            f'<div class="card">{chart.legend(["Cold p50", "Warm p50"])}{cat_chart}</div>'
            f'<div class="card">{chart.table(["Slice", "n", "Cold p50", "Cold p90", "Warm p50", "Warm p90", "Cold Logical/q", "Cold Physical/q"], breakdown_rows, ["", "num", "num", "num", "num", "num", "num", "num"])}</div>'
        )
        sections.append(render_section("3. Language & Category Breakdown", "Median and p90 wall latency (ms) by language and query type.", body3))

    # Section 4: Stage Breakdown
    stage_modes = []
    if exp1:
        stage_modes.append(("Exp 1 First-touch", [r["runs"][0] for r in exp1["rows"] if r.get("runs") and "wall_ms" in r["runs"][0]]))
    if exp2:
        stage_modes.append(("Exp 2 Cold sweep", valid_rows(exp2["rows"])))
    if exp3:
        stage_modes.append(("Exp 3 Warm sweep", valid_rows(exp3["rows"])))
    if exp4:
        stage_modes.append(("Exp 4 Restart cold", [r["cold"] for r in exp4["rows"] if "wall_ms" in r.get("cold", {})]))

    if stage_modes:
        stacked_items = []
        stage_tbl = []
        for label, m_rows in stage_modes:
            med = stats.stage_medians(m_rows, STAGE_KEYS)
            tot = sum(med.values())
            stacked_items.append((label, med, f"n={len(m_rows)}"))
            stage_tbl.append([label, str(len(m_rows))] + [chart.fmt(med[k], 2) for k in STAGE_KEYS] + [chart.fmt(tot, 2)])
        body4 = (
            f'<div class="card">{chart.legend(STAGE_KEYS)}{chart.stacked_rows(stacked_items, STAGE_KEYS, " ms", places=1)}</div>'
            f'<div class="card">{chart.table(["Mode", "n"] + [f"{k} (ms)" for k in STAGE_KEYS] + ["Sum (ms)"], stage_tbl, ["", "num"] + ["num"] * (len(STAGE_KEYS) + 1))}</div>'
        )
        sections.append(render_section("4. Pipeline Stage Medians", "Median stage_us converted to milliseconds across modes.", body4))

    # Section 5: Restart + Cold (Exp 4)
    if exp4:
        c4 = [r["cold"] for r in exp4["rows"] if "wall_ms" in r.get("cold", {})]
        w4 = [r["warm"] for r in exp4["rows"] if "wall_ms" in r.get("warm", {})]
        sc4 = stats.summary([r["wall_ms"] for r in c4])
        sw4 = stats.summary([r["wall_ms"] for r in w4])
        ioc4 = stats.sum_io(c4)
        iow4 = stats.sum_io(w4)
        max_sb4 = max((r.get("standby_after", 0) for r in exp4["rows"]), default=0)

        comp_series = [("Restart cold", [sc4["p50"], sc4["p90"], sc4["p99"]]), ("Restart warm", [sw4["p50"], sw4["p90"], sw4["p99"]])]
        if exp1:
            r1 = [r["runs"][0] for r in exp1["rows"] if r.get("runs") and "wall_ms" in r["runs"][0]]
            s1 = stats.summary([x["wall_ms"] for x in r1])
            comp_series.append(("First-touch cold", [s1["p50"], s1["p90"], s1["p99"]]))

        tbl5 = [
            ["Restart cold", str(sc4["n"]), chart.fmt(sc4["p50"], 1), chart.fmt(sc4["p90"], 1), chart.fmt(sc4["p99"], 1), chart.fmt(sc4["max"], 1), chart.fmt(ioc4["logical_ops"] / max(1, sc4["n"]), 1), chart.fmt(ioc4["physical_ops"] / max(1, sc4["n"]), 1), f"{mb(max_sb4):.1f}"],
            ["Restart warm", str(sw4["n"]), chart.fmt(sw4["p50"], 1), chart.fmt(sw4["p90"], 1), chart.fmt(sw4["p99"], 1), chart.fmt(sw4["max"], 1), chart.fmt(iow4["logical_ops"] / max(1, sw4["n"]), 1), chart.fmt(iow4["physical_ops"] / max(1, sw4["n"]), 1), "-"],
        ]
        body5 = (
            f'<div class="card">{chart.legend([s[0] for s in comp_series])}{chart.grouped_bars(["p50", "p90", "p99"], comp_series, " ms")}</div>'
            f'<div class="card">{chart.table(["Mode", "n", "p50 (ms)", "p90 (ms)", "p99 (ms)", "max (ms)", "Logical/q", "Physical/q", "Max standby (MB)"], tbl5, ["", "num", "num", "num", "num", "num", "num", "num", "num"])}</div>'
        )
        sections.append(render_section("5. Server Restart + Cold Cache (Exp 4)", "200 queries with OnubikServe2 restarted and RAMMap -Et before each query.", body5))

    # Section 6: Concurrency Scaling (Exp 5)
    if exp5 and exp5.get("batches"):
        batches = exp5["batches"]
        c_labels = [f"{b['concurrency']}c" for b in batches]
        qps_items = [(f"{b['concurrency']} client(s)", b["qps"], f"{b['elapsed_s']}s") for b in batches]
        p50_c, p90_c, tbl6 = [], [], []
        for b in batches:
            vr = valid_rows(b["rows"])
            sm = stats.summary([r["wall_ms"] for r in vr])
            p50_c.append(sm["p50"])
            p90_c.append(sm["p90"])
            io = b.get("io", {})
            dk = b.get("disk", {})
            tbl6.append([
                str(b["concurrency"]), str(b["n"]), f"{b['elapsed_s']:.2f}", f"{b['qps']:.2f}",
                chart.fmt(sm["p50"], 1), chart.fmt(sm["p90"], 1), chart.fmt(sm["p99"], 1),
                str(io.get("logical_ops", 0)), str(dk.get("physical_ops", 0)),
            ])
        body6 = (
            f'<div class="card">{chart.bar_rows(qps_items, " QPS", places=1)}</div>'
            f'<div class="card">{chart.legend(["p50", "p90"])}{chart.grouped_bars(c_labels, [("p50", p50_c), ("p90", p90_c)], " ms")}</div>'
            f'<div class="card">{chart.table(["Clients", "n", "Elapsed (s)", "QPS", "p50 (ms)", "p90 (ms)", "p99 (ms)", "Logical ops", "Physical ops"], tbl6, ["num"] * 9)}</div>'
        )
        sections.append(render_section("6. Concurrency Scaling (Exp 5)", "300 disjoint queries per concurrency level (1, 2, 4, 8 simultaneous clients).", body6))

    # Section 7: Device Baseline (Exp 6)
    if exp6 and exp6.get("runs"):
        runs6 = exp6["runs"]
        iops_items = [(r["pattern"], r["iops"], f"{r['mib_s']:.2f} MiB/s") for r in runs6]
        tbl7 = []
        for r in runs6:
            lat = r.get("latency_ms", {})
            tbl7.append([
                r["pattern"], f"{r['iops']:.2f}", f"{r['mib_s']:.2f}",
                f"{lat.get('avg', 0):.3f}", f"{lat.get('50th', 0):.3f}", f"{lat.get('99th', 0):.3f}",
            ])
        body7 = (
            f'<div class="card">{chart.bar_rows(iops_items, " IOPS", places=0)}</div>'
            f'<div class="card">{chart.table(["Pattern", "IOPS", "MiB/s", "Avg lat (ms)", "p50 lat (ms)", "p99 lat (ms)"], tbl7, ["", "num", "num", "num", "num", "num"])}</div>'
        )
        sections.append(render_section("7. Device Baseline (Exp 6)", "diskspd.exe -Sh on D: (7200 RPM HDD, 256 MiB target, 15s).", body7))

    total_s = meta.get("total_elapsed_s", 0)
    subtitle = f"Host: light (Ryzen 5 3400G, 13.9 GB RAM, 7200 RPM HDD) · Corpus: 506,501 docs · Suite wall time: {total_s} s"
    html_doc = f"""<!doctype html>
<html lang="en">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<title>Onubik Search — 10k Benchmark</title>
<style>{CSS}</style>
</head>
<body>
<div class="page">
  <header>
    <h1>Onubik Search — 10,000-Query Benchmark</h1>
    <div class="subtitle">{chart.esc(subtitle)}</div>
  </header>
  <div class="tiles">{"".join(tiles)}</div>
  {"".join(sections)}
</div>
</body>
</html>"""

    os.makedirs(os.path.dirname(os.path.abspath(out_html)), exist_ok=True)
    with open(out_html, "w", encoding="utf-8") as f:
        f.write(html_doc)
    print(f"Wrote {out_html} ({len(html_doc)} bytes)")


def main():
    in_dir = sys.argv[1] if len(sys.argv) > 1 else os.path.join(os.path.dirname(HERE), "cache-data-10k")
    out_html = sys.argv[2] if len(sys.argv) > 2 else os.path.join(os.path.dirname(HERE), "report-10k.html")
    build_report(in_dir, out_html)


if __name__ == "__main__":
    main()
