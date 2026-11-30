import json
import os
import sys

import chart as c
import report as rp

STYLE = """
:root{color-scheme:light;
--bg:#fcfcfb;--surface-1:#fff;--surface-2:#f4f4f1;--fg:#0b0b0b;--fg-2:#52514e;--muted:#7b7a74;
--line:#e4e4df;--series-1:#2a78d6;--series-2:#eb6834;--series-3:#1baf7a;--series-4:#eda100;
--good:#0ca30c;--warning:#fab219;--critical:#d03b3b}
@media (prefers-color-scheme:dark){:root:not([data-theme=light]){color-scheme:dark;
--bg:#131312;--surface-1:#1a1a19;--surface-2:#222221;--fg:#f0efec;--fg-2:#c3c2b7;--muted:#8e8d85;
--line:#2e2e2c;--series-1:#3987e5;--series-2:#d95926;--series-3:#199e70;--series-4:#c98500}}
:root[data-theme=dark]{color-scheme:dark;
--bg:#131312;--surface-1:#1a1a19;--surface-2:#222221;--fg:#f0efec;--fg-2:#c3c2b7;--muted:#8e8d85;
--line:#2e2e2c;--series-1:#3987e5;--series-2:#d95926;--series-3:#199e70;--series-4:#c98500}
*{box-sizing:border-box}
body{margin:0;background:var(--bg);color:var(--fg);
font:15px/1.6 -apple-system,BlinkMacSystemFont,"Segoe UI",Roboto,"Noto Sans Bengali",sans-serif}
.wrap{max-width:1060px;margin:0 auto;padding:40px 16px 80px}
h1{font-size:30px;line-height:1.2;margin:0 0 6px;letter-spacing:-.4px}
.sub{color:var(--fg-2);margin:0 0 4px}
.meta{color:var(--muted);font-size:13px;margin:0 0 34px}
h2{font-size:20px;margin:44px 0 6px;letter-spacing:-.2px}
h3{font-size:16px;margin:28px 0 6px}
.lead{color:var(--fg-2);margin:0 0 18px;max-width:72ch}
p{max-width:76ch}
section{border-top:1px solid var(--line);padding-top:8px}
.tiles{display:grid;grid-template-columns:repeat(auto-fit,minmax(168px,1fr));gap:12px;margin:0 0 20px}
.tile{background:var(--surface-1);border:1px solid var(--line);border-radius:10px;padding:14px}
.tile-label{font-size:12px;color:var(--muted);text-transform:uppercase;letter-spacing:.4px}
.tile-value{font-size:27px;font-weight:600;margin:4px 0 2px;letter-spacing:-.6px}
.tile-unit{font-size:14px;color:var(--fg-2);font-weight:400;margin-left:3px}
.tile-note{font-size:12px;color:var(--muted);line-height:1.4}
.row{display:flex;align-items:center;gap:12px;margin:5px 0}
.row-label{width:210px;flex:none;font-size:13px}
.row-label .note{display:block;color:var(--muted);font-size:11px}
.track{flex:1;background:var(--surface-2);border-radius:5px;height:17px;overflow:hidden;min-width:40px}
.fill{height:100%;border-radius:0 4px 4px 0}
.stack{display:flex;height:100%;gap:2px}
.seg{display:block;height:100%}
.seg:first-child{border-radius:4px 0 0 4px}.seg:last-child{border-radius:0 4px 4px 0}
.row-value{width:92px;flex:none;text-align:right;font-variant-numeric:tabular-nums;font-size:13px;color:var(--fg-2)}
.legend{display:flex;flex-wrap:wrap;gap:14px;margin:6px 0 10px;font-size:12px;color:var(--fg-2)}
.key{display:flex;align-items:center;gap:6px}
.key i{width:11px;height:11px;border-radius:3px;display:block}
figure{margin:0 0 18px;background:var(--surface-1);border:1px solid var(--line);border-radius:10px;padding:14px}
figcaption{font-size:12px;color:var(--muted);margin-top:8px;line-height:1.5}
.chart{width:100%;height:auto;display:block}
.grid{stroke:var(--line);stroke-width:1}
.axis{fill:var(--muted);font-size:11px}
.pair{display:grid;grid-template-columns:1fr 1fr;gap:16px}
@media(max-width:780px){.pair{grid-template-columns:1fr}.row-label{width:130px}}
table{border-collapse:collapse;width:100%;font-size:13px;margin:12px 0}
th,td{padding:7px 9px;border-bottom:1px solid var(--line);text-align:left}
th{color:var(--muted);font-weight:500;font-size:11px;text-transform:uppercase;letter-spacing:.4px}
td.num{text-align:right;font-variant-numeric:tabular-nums}
tbody tr:hover{background:var(--surface-2)}
.scroll{overflow-x:auto;max-height:560px;overflow-y:auto}
details{background:var(--surface-1);border:1px solid var(--line);border-radius:10px;padding:12px 14px;margin:12px 0}
summary{cursor:pointer;font-size:14px}
.hint{font-size:12px;color:var(--muted);margin:8px 0 0}
.callout{background:var(--surface-2);border-left:3px solid var(--series-1);border-radius:6px;padding:12px 14px;margin:16px 0}
.callout p{margin:0 0 8px}.callout p:last-child{margin:0}
code{background:var(--surface-2);padding:1px 5px;border-radius:4px;font-size:13px}
ol,ul{max-width:76ch;color:var(--fg-2)}li{margin:6px 0}
"""

WHY = """
<div class="callout">
<p><strong>The short answer.</strong> Nothing about the query changes. What changes is
where the bytes come from. A query whose pages are already in RAM finishes in about
13 ms. The same query, with the file cache emptied first, takes about 1,440 ms — and
in the worst case measured here, 4,495 ms.</p>
<p>Both ask the engine for almost exactly the <strong>same number of reads</strong>:
141 against 135. That is the central measurement in this report. The work is identical.
Only the share of reads that reach a spinning platter changes — from 212 per query down
to zero.</p>
</div>
<h3>There are three regimes, not two</h3>
<p>This is why the same search can take two seconds once and a quarter of a second
another time, with no code change in between:</p>
<table><thead><tr><th>regime</th><th>what is in RAM</th><th>median</th></tr></thead>
<tbody>
<tr><td><strong>Completely cold</strong></td><td>nothing — file cache emptied</td><td>1,440 ms</td></tr>
<tr><td><strong>Partially warm</strong></td><td>shared structures cached, this term's postings not</td><td>257 ms</td></tr>
<tr><td><strong>Fully cached</strong></td><td>everything this query touches</td><td>13 ms</td></tr>
</tbody></table>
<p>The middle row is the one people actually hit. After a few hundred searches the
term dictionary's upper levels, the catalog's interior B-tree pages and the hot parts
of the index are all resident, and they are shared by every query. A brand-new keyword
then only has to fetch <em>its own</em> postings and the ten documents it matched —
expensive, but a fraction of a truly cold start. That is the 257 ms case, and it is a
hundredfold better than cold while still twenty times worse than warm.</p>
<h3>The four places a byte can come from</h3>
<ol>
<li><strong>Inside the process.</strong> Tantivy holds the term dictionary's top levels
and the spelling FSTs in its own heap. Restarting the server throws these away — which
is why a restart plus a cold cache costs 1,853 ms against 1,440 ms for a cold cache
alone.</li>
<li><strong>The OS page cache.</strong> Recently read file pages, kept in RAM. A hit
here is a memory copy, measured in microseconds. This is the cache that matters.</li>
<li><strong>The standby list.</strong> Pages evicted from active use but not yet
reused — still RAM, still fast. 7.4 GB of it on this machine. You cannot measure a
cold query without emptying it, and emptying it is the step that is easy to get
wrong.</li>
<li><strong>The disk.</strong> A 7200 RPM platter: 165 random 4 KB reads per second,
about 6 ms each, no matter how many cores sit idle.</li>
</ol>
<h3>Why a brand-new keyword is slow</h3>
<p>A search for a word the server has not seen touches structures that are spread across
the index by design, and each step depends on the one before it:</p>
<ul>
<li>the <strong>term dictionary</strong> — locate the word among 1,533,894 terms;</li>
<li>its <strong>postings list</strong> — the chunks containing it, at an arbitrary offset;</li>
<li>the <strong>positions</strong> — for phrase matching and highlighting;</li>
<li>a <strong>catalog row</strong> per result — ten lookups scattered through 4,613 MB
of SQLite;</li>
<li>a <strong>packfile read</strong> per result — ten more seeks, to decompress enough
body text for a snippet.</li>
</ul>
<p>That is dozens of independent locations, and they cannot be overlapped: you cannot
read the postings until the dictionary has told you where they are. On an SSD each
costs microseconds. On a platter each is a seek, and the seeks add up in series. At
165 random reads per second, 212 reads is 1.3 seconds of pure waiting — which is
almost exactly the 1,440 ms measured.</p>
<h3>Why the second ask is nearly free</h3>
<p>Every page the first ask pulled in is now resident, and its neighbours came along
free because the OS reads in blocks larger than the request — on run 1 the disk performs
<em>1.50 physical reads for every read asked for</em>, and that over-reading is what
makes run 2 fast. A repeated query walks the same path through the same pages and never
reaches the device: 0.2 physical reads per query, then 0.0.</p>
<p>Popular terms stay warm because other queries keep touching them; rare ones fall out.
That is why the latency distribution is a long smear rather than two clean peaks.</p>
"""


def main():
    data = {}
    device_path = os.path.join(sys.argv[1], "device.json")
    device = json.load(open(device_path, encoding="utf-8")) if os.path.exists(device_path) else {}
    for name in ("warm", "warm2", "warmup-discard", "repeat", "firsttouch", "cold", "restart", "restart2"):
        path = os.path.join(sys.argv[1], name + ".json")
        data[name] = json.load(open(path, encoding="utf-8"))["rows"] if os.path.exists(path) else []

    first_touch = data["firsttouch"]
    warm = data["warm2"] or data["warm"]
    first_sweep = data["warmup-discard"] or data["warm"]
    restart = data["restart2"] or data["restart"]
    cold = [{"q": r["q"], "cat": r["cat"], "lang": r["lang"],
             "cold": r["runs"][0], "warm": r["runs"][-1]}
            for r in first_touch if len(r["runs"]) >= 2] or data["cold"]
    repeat = first_touch or data["repeat"]
    label = os.environ.get("ONUBIK_LABEL", "Onubik Search — cache behaviour on a 7200 RPM HDD")
    host = os.environ.get("ONUBIK_HOST", "")
    corpus = os.environ.get("ONUBIK_CORPUS", "")

    body = [
        f"<h1>{c.esc(label)}</h1>",
        f'<p class="sub">{c.esc(corpus)}</p>' if corpus else "",
        f'<p class="meta">{c.esc(host)}</p>' if host else "",
        f'<div class="tiles">{rp.build_hero(warm, cold)}</div>',
        rp.section(
            "Why the same query takes two seconds, then ten milliseconds",
            "This is the question the whole report exists to answer. The measurements follow; "
            "this is the mechanism.", WHY),
        rp.section(
            "Asking the same question six times in a row",
            "The file cache was emptied, then each query was issued six times back to back "
            "with nothing in between. Latency collapses while the work stays identical.",
            rp.build_repeat(repeat)) if repeat else "",
        rp.section(
            "Proof that the cold readings were cold",
            "The mistake this check exists to catch.",
            rp.build_integrity(first_touch)) if first_touch else "",
        rp.section(
            "The whole query set, cold then cached",
            "Every query in the set asked once with a cold cache and once warm.",
            rp.build_sweeps(first_sweep, warm)) if first_sweep else "",
        rp.section(
            "Cold versus warm, measured properly",
            "The RAM cache was emptied before every cold reading, so these are true "
            "first-touch numbers rather than a warm cache in disguise.",
            rp.build_cold_warm(cold, restart)) if cold else "",
        rp.section(
            "Where the time actually goes",
            "The server times each stage of a query. Cold and warm spend it very differently.",
            rp.build_stages(warm, cold)) if cold else "",
        rp.section(
            "The disk underneath, measured on its own",
            "Every number above is bounded by these. Measured with diskspd on the same drive, "
            "outside the search engine.", rp.build_device(device)) if device else "",
        rp.section(
            "Bangla against English",
            "Two scripts, one index, one disk.", rp.build_language(warm)),
        rp.section(
            "By kind of query",
            "Whole titles, word pairs, quoted phrases, single words and deliberate typos.",
            rp.build_category(warm)),
        rp.section(
            "The slowest warm queries",
            "Even with caches hot, some queries reach the disk. These are the ones that did.",
            rp.build_slowest(warm)),
        rp.section(
            "Every measurement",
            "The complete warm sweep, one row per query.",
            f'<details><summary>Show all {len(warm)} queries</summary>'
            f'<div class="scroll">{rp.build_full(warm)}</div></details>'),
    ]
    page = (
        "<!DOCTYPE html><html lang=\"en\"><head><meta charset=\"utf-8\">"
        "<meta name=\"viewport\" content=\"width=device-width, initial-scale=1\">"
        "<title>Cache Behaviour Report</title>"
        f"<style>{STYLE}</style></head><body><div class=\"wrap\">"
        + "".join(x for x in body if x)
        + "</div></body></html>"
    )
    open(sys.argv[2], "w", encoding="utf-8").write(page)
    print("wrote %s (%d warm, %d repeat, %d cold, %d restart)"
          % (sys.argv[2], len(warm), len(repeat), len(cold), len(restart)))


main()
