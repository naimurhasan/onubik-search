import json
import sys

import chart as c
import stats as st

STAGES = ["retrieve", "rerank", "sql_rows", "unpack", "highlight", "collapse", "correct", "parse"]
CAT_NOTE = {
    "title": "whole article title",
    "pair": "first two words",
    "phrase": "quoted phrase",
    "single": "one long word",
    "typo": "title with a character deleted",
    "banglish": "Latin-typed Bangla",
    "nonsense": "should match nothing",
}


def ok(row):
    return row and "error" not in row


def walls(rows):
    return [r["wall_ms"] for r in rows if ok(r)]


def reads(rows, key, field):
    return sum(r.get(key, {}).get(field, 0) for r in rows if ok(r))


def stage_mean(rows):
    out = {}
    good = [r for r in rows if ok(r)]
    if not good:
        return out
    for s in STAGES:
        total = sum(r.get("stage_us", {}).get(s, 0) for r in good)
        if total:
            out[s] = total / len(good) / 1000.0
    return out


def hit_tile(rows, label):
    logical = reads(rows, "io", "logical_ops")
    physical = reads(rows, "disk", "physical_ops")
    n = max(1, len([r for r in rows if ok(r)]))
    return c.tile(label, c.fmt(100.0 * st.ram_share(logical, physical), 1), "%",
                  "%s reads asked per query, %s reached the disk"
                  % (c.fmt(logical / n, 0), c.fmt(physical / n, 1)))


def section(title, lead, body):
    return f"""<section><h2>{c.esc(title)}</h2>
<p class="lead">{lead}</p>
{body}</section>"""


def build_hero(warm, cold):
    w = st.summary(walls(warm))
    cold_first = [r["cold"] for r in cold]
    cold_s = st.summary(walls(cold_first))
    return "".join([
        c.tile("Warm p50", c.fmt(w["p50"], 1), "ms", "%d queries, caches hot" % w["n"]),
        c.tile("Cold p50", c.fmt(cold_s["p50"], 0), "ms", "%d queries, RAM cache emptied" % cold_s["n"]),
        c.tile("Cold penalty", c.fmt(cold_s["p50"] / max(w["p50"], 0.001), 0), "x", "slower on first touch"),
        hit_tile(warm, "Warm cache hit rate"),
        hit_tile(cold_first, "Cold cache hit rate"),
        c.tile("Warm p99", c.fmt(w["p99"], 0), "ms", "worst 1% when hot"),
    ])


def build_repeat(repeat):
    times = max(len(r["runs"]) for r in repeat)
    labels = [str(i + 1) for i in range(times)]
    lat, p90, phys, logi = [], [], [], []
    for i in range(times):
        runs = [r["runs"][i] for r in repeat if len(r["runs"]) > i and ok(r["runs"][i])]
        lat.append(st.percentile(walls(runs), 0.5))
        p90.append(st.percentile(walls(runs), 0.9))
        phys.append(reads(runs, "disk", "physical_ops") / max(1, len(runs)))
        logi.append(reads(runs, "io", "logical_ops") / max(1, len(runs)))
    rows = [
        (labels[i],
         "%s ms" % c.fmt(lat[i], 1),
         "%s ms" % c.fmt(p90[i], 1),
         "%s" % c.fmt(logi[i], 0),
         "%s" % c.fmt(phys[i], 1),
         "%s" % c.fmt(st.amplification(logi[i], phys[i]), 2),
         "%s%%" % c.fmt(100.0 * st.ram_share(logi[i], phys[i]), 1))
        for i in range(times)
    ]
    chart = c.line_chart(labels, [("median latency (ms)", lat)], " ms", log=True)
    chart2 = c.line_chart(labels, [("physical reads", phys), ("logical reads", logi)], "")
    table = c.table(
        ["run", "median", "p90", "reads asked", "reads from disk",
         "disk reads per asked read", "served from RAM"],
        rows, ["", "num", "num", "num", "num", "num", "num"])
    return (
        f'<div class="pair"><figure>{chart}<figcaption>Median latency by repeat number '
        f'(log scale) — {len(repeat)} queries, each asked {times} times in a row.</figcaption></figure>'
        f'<figure>{c.legend(["physical reads", "logical reads"])}{chart2}'
        f'<figcaption>Reads per query. The number the engine asks for barely moves; the '
        f'number that reaches the platter falls to zero. On run 1 the disk actually does '
        f'<em>more</em> reads than were asked for, because the OS reads ahead in blocks '
        f'larger than the request.</figcaption>'
        f"</figure></div>{table}"
    )


def build_cold_warm(cold, restart):
    rows = []
    for name, data in (("standby list emptied", cold), ("server restarted + cache emptied", restart)):
        if not data:
            continue
        first = [r["cold"] for r in data]
        second = [r["warm"] for r in data]
        fs, ss = st.summary(walls(first)), st.summary(walls(second))
        rows.append((
            name,
            "%s ms" % c.fmt(fs["p50"], 0),
            "%s ms" % c.fmt(fs["p90"], 0),
            "%s ms" % c.fmt(fs["max"], 0),
            "%s ms" % c.fmt(ss["p50"], 1),
            "%sx" % c.fmt(fs["p50"] / max(ss["p50"], 0.001), 0),
            "%s" % c.fmt(reads(first, "disk", "physical_ops") / max(1, len(first)), 0),
        ))
    table = c.table(
        ["scenario", "first ask p50", "p90", "worst", "second ask p50", "penalty", "disk reads/query"],
        rows, ["", "num", "num", "num", "num", "num", "num"])
    edges = [5, 10, 25, 50, 100, 250, 500, 1000, 2500]
    labels = st.bucket_labels(edges, "")
    cold_h = st.histogram(walls([r["cold"] for r in cold]), edges)
    warm_h = st.histogram(walls([r["warm"] for r in cold]), edges)
    hist = c.grouped_bars(labels, [("first ask", cold_h), ("second ask", warm_h)], " queries", width=760)
    return (
        f'<figure>{c.legend(["first ask", "second ask"])}{hist}'
        f'<figcaption>Latency distribution in milliseconds, same {len(cold)} queries asked twice. '
        f'The first ask spreads across seconds; the second collapses into the left-hand buckets.'
        f"</figcaption></figure>{table}"
    )


def build_stages(warm, cold):
    warm_s = stage_mean(warm)
    cold_s = stage_mean([r["cold"] for r in cold])
    keys = [k for k in STAGES if k in warm_s or k in cold_s]
    items = [("warm (cache hot)", warm_s, ""), ("cold (cache emptied)", cold_s, "")]
    rows = [(k,
             "%s ms" % c.fmt(warm_s.get(k, 0), 2),
             "%s ms" % c.fmt(cold_s.get(k, 0), 1),
             "%sx" % c.fmt(cold_s.get(k, 0) / max(warm_s.get(k, 0), 0.001), 0))
            for k in keys]
    return (
        f'{c.legend(keys[:4])}{c.stacked_rows(items, keys, " ms")}'
        f'<p class="hint">Server-side stage timers, mean per query. Bars are to scale against each other.</p>'
        + c.table(["stage", "warm mean", "cold mean", "ratio"], rows, ["", "num", "num", "num"])
    )


def build_language(warm):
    groups = st.group(warm, "lang")
    names = [k for k in ("bn", "en") if k in groups]
    pretty = {"bn": "Bangla", "en": "English"}
    rows = []
    for k in names:
        g = [r for r in groups[k] if ok(r)]
        s = st.summary(walls(g))
        logical = reads(g, "io", "logical_ops") / max(1, len(g))
        physical = reads(g, "disk", "physical_ops") / max(1, len(g))
        bytes_ = reads(g, "io", "logical_bytes") / max(1, len(g))
        rows.append((pretty[k], s["n"], "%s ms" % c.fmt(s["p50"], 1), "%s ms" % c.fmt(s["p90"], 1),
                     "%s ms" % c.fmt(s["p99"], 0), c.fmt(logical, 0), c.fmt(physical, 1),
                     "%s KB" % c.fmt(bytes_ / 1024.0, 0),
                     "%s%%" % c.fmt(100.0 * st.ram_share(logical, physical), 1)))
    cats = [pretty[k] for k in names]
    p50 = [st.percentile(walls([r for r in groups[k] if ok(r)]), 0.5) for k in names]
    p90 = [st.percentile(walls([r for r in groups[k] if ok(r)]), 0.9) for k in names]
    bars = c.grouped_bars(cats, [("p50", p50), ("p90", p90)], " ms", width=420, height=200)
    return (
        f'<div class="pair"><figure>{c.legend(["p50", "p90"])}{bars}'
        f'<figcaption>Warm latency by language.</figcaption></figure>'
        f'<div>{c.table(["language", "queries", "p50", "p90", "p99", "logical reads", "disk reads", "read volume", "cache hit"], rows, ["", "num", "num", "num", "num", "num", "num", "num", "num"])}</div></div>'
    )


def build_category(warm):
    groups = st.group(warm, "cat")
    order = [k for k in CAT_NOTE if k in groups] + [k for k in groups if k not in CAT_NOTE]
    items, rows = [], []
    for k in order:
        g = [r for r in groups[k] if ok(r)]
        if not g:
            continue
        s = st.summary(walls(g))
        logical = reads(g, "io", "logical_ops") / max(1, len(g))
        physical = reads(g, "disk", "physical_ops") / max(1, len(g))
        items.append((k, s["p50"], CAT_NOTE.get(k, "")))
        rows.append((k, s["n"], "%s ms" % c.fmt(s["p50"], 1), "%s ms" % c.fmt(s["p90"], 1),
                     "%s ms" % c.fmt(s["max"], 0), c.fmt(logical, 0), c.fmt(physical, 1),
                     "%s%%" % c.fmt(100.0 * st.ram_share(logical, physical), 1),
                     c.fmt(sum(1 for r in g if r.get("hits", 0) == 0), 0)))
    return (
        c.bar_rows(items, " ms", c.SERIES[2])
        + c.table(["category", "queries", "p50", "p90", "worst", "logical reads", "disk reads",
                   "cache hit", "zero-hit"], rows,
                  ["", "num", "num", "num", "num", "num", "num", "num", "num"])
    )


def build_slowest(warm, n=25):
    good = sorted([r for r in warm if ok(r)], key=lambda r: -r["wall_ms"])[:n]
    rows = [(r["q"][:46], r["lang"], r["cat"], "%s ms" % c.fmt(r["wall_ms"], 1),
             "%s ms" % c.fmt(r.get("server_ms", 0), 0),
             c.fmt(r.get("io", {}).get("logical_ops", 0), 0),
             c.fmt(r.get("disk", {}).get("physical_ops", 0), 0),
             "%s KB" % c.fmt(r.get("io", {}).get("logical_bytes", 0) / 1024.0, 0),
             r.get("hits", 0)) for r in good]
    return c.table(["query", "lang", "kind", "wall", "server", "logical reads", "disk reads",
                    "read volume", "hits"], rows,
                   ["", "", "", "num", "num", "num", "num", "num", "num"])


def build_full(warm):
    rows = [(r["q"][:60], r.get("lang", ""), r.get("cat", ""),
             "%s ms" % c.fmt(r["wall_ms"], 1) if ok(r) else "error",
             c.fmt(r.get("io", {}).get("logical_ops", 0), 0) if ok(r) else "",
             c.fmt(r.get("disk", {}).get("physical_ops", 0), 0) if ok(r) else "",
             r.get("hits", 0) if ok(r) else "") for r in warm]
    return c.table(["query", "lang", "kind", "wall", "logical reads", "disk reads", "hits"],
                   rows, ["", "", "", "num", "num", "num", "num"])


def build_device(dev):
    disk = dev.get("disk", [])
    items = [(d["pattern"], d["mib_s"], d["note"]) for d in disk]
    rows = [(d["pattern"], c.fmt(d["iops"], 0), "%s MiB/s" % c.fmt(d["mib_s"], 2),
             "%s ms" % c.fmt(1000.0 / d["iops"], 2) if d["iops"] else "-", d["note"])
            for d in disk]
    seq = max((d["mib_s"] for d in disk), default=1)
    rnd = min((d["mib_s"] for d in disk), default=1)
    ratio = seq / rnd if rnd else 0
    stores = c.table(["store", "size"],
                     [(s["name"], "%s MB" % c.fmt(s["mb"], 0)) for s in dev.get("stores", [])],
                     ["", "num"])
    mem = dev.get("memory", {})
    tiles = "".join([
        c.tile("Random 4 KB throughput", c.fmt(rnd, 2), "MiB/s", "one read at a time"),
        c.tile("Sequential throughput", c.fmt(seq, 0), "MiB/s", "1 MB blocks"),
        c.tile("Penalty for seeking", c.fmt(ratio, 0), "x", "same platter, same bytes"),
        c.tile("RAM available as cache", c.fmt(mem.get("standby_bytes", 0) / 1e9, 1), "GB",
               "of %s GB total" % c.fmt(mem.get("total_gb", 0), 1)),
    ])
    return (
        f'<div class="tiles">{tiles}</div>'
        + c.bar_rows(items, " MiB/s", c.SERIES[1], 2)
        + c.table(["pattern", "IOPS", "throughput", "per read", "why it matters"], rows,
                  ["", "num", "num", "num", ""])
        + '<h3>What has to fit in RAM</h3>'
        + stores
        + '<p class="hint">Total on disk is 7.9 GB against 13.9 GB of RAM, so after enough '
          'queries the whole corpus can be cached. That is why the warm numbers are as good '
          'as they are, and why they would not survive a corpus ten times larger.</p>'
    )


def build_integrity(ft):
    before = [r.get("standby_before", 0) / 1048576.0 for r in ft]
    after = [r.get("standby_after", 0) / 1048576.0 for r in ft]
    dropped = sum(1 for a in after if a < 500)
    bs, as_ = st.summary(before), st.summary(after)
    tiles = "".join([
        c.tile("File cache at measurement", c.fmt(as_["p50"], 0), "MB",
               "median, immediately after RAMMap -Et; peak %s MB" % c.fmt(as_["max"], 0)),
        c.tile("Cache left by one query", c.fmt(max(0.0, bs["p50"]), 0), "MB",
               "what the previous query had warmed before it was cleared again"),
        c.tile("Readings verified cold", "%d/%d" % (dropped, len(ft)), "",
               "file cache under 500 MB at the moment of measurement"),
    ])
    note = (
        '<p>Every cold reading in this report is paired with the Windows standby-list '
        'size taken immediately before and after the cache was emptied, so the claim '
        '"this was cold" is measured rather than asserted. This check exists because an '
        'earlier run of this report used RAMMap\'s <code>-Ew</code> flag, which empties '
        'working sets and leaves the file cache untouched: every cold number it produced '
        'was a warm one, and nothing in the output revealed it. <code>-Et</code> is the '
        'flag that empties the standby list.</p>'
    )
    return f'<div class="tiles">{tiles}</div>{note}'


def build_sweeps(first_sweep, warm_sweep):
    rows = []
    for name, data in (("first ask of each query", first_sweep), ("same queries, now cached", warm_sweep)):
        if not data:
            continue
        good = [r for r in data if ok(r)]
        s = st.summary(walls(good))
        logical = reads(good, "io", "logical_ops")
        physical = reads(good, "disk", "physical_ops")
        rows.append((name, s["n"], "%s ms" % c.fmt(s["p50"], 1), "%s ms" % c.fmt(s["p90"], 1),
                     "%s ms" % c.fmt(s["p99"], 0), "%s ms" % c.fmt(s["max"], 0),
                     c.fmt(logical / max(1, len(good)), 0),
                     c.fmt(physical / max(1, len(good)), 1),
                     "%s%%" % c.fmt(100.0 * st.ram_share(logical, physical), 1)))
    edges = [5, 10, 20, 50, 100, 250, 500, 1000, 2000]
    labels = st.bucket_labels(edges, "")
    series = []
    if first_sweep:
        series.append(("first ask", st.histogram(walls([r for r in first_sweep if ok(r)]), edges)))
    if warm_sweep:
        series.append(("cached", st.histogram(walls([r for r in warm_sweep if ok(r)]), edges)))
    hist = c.grouped_bars(labels, series, " queries", width=760) if series else ""
    return (
        f'<figure>{c.legend([n for n, _ in series])}{hist}'
        f'<figcaption>Latency in milliseconds across the full {len(warm_sweep or first_sweep)}-query '
        f'set, asked once cold and once cached. Note the first-ask distribution has no left peak at all.'
        f'</figcaption></figure>'
        + c.table(["sweep", "queries", "p50", "p90", "p99", "worst", "logical reads/query",
                   "disk reads/query", "cache hit"], rows,
                  ["", "num", "num", "num", "num", "num", "num", "num", "num"])
    )


def runs_at(ft, i):
    return [r["runs"][i] for r in ft if len(r["runs"]) > i and ok(r["runs"][i])]
