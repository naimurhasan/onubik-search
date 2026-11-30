# Task: a 10,000-query benchmark and a chart-only report

## What this repo is

Onubik Search — a Bangla + English search engine in Rust, built on Tantivy 0.27 as an
embedded library. Three stores: a Tantivy index (what matches), a SQLite catalog
(metadata), and zstd packfiles (body text, addressed by `pack_id`/`offset`/`len`).

The live index runs on a **Windows machine, not the dev Mac** — the whole point of the
exercise is measuring a 7200 RPM spinning disk.

## What I want

**A benchmark of 10,000 queries, and a report that is charts and tables only.**

The previous report had long explanatory prose. Delete that approach entirely. The new
report must contain:

- numbers, tables, and charts
- axis labels, units, legends, and short captions of at most one line
- **no explanatory paragraphs, no narrative sections, no "why this happens" text**

If a reader needs prose to understand it, make the chart clearer instead of adding a
paragraph.

## Where things are (Windows machine, hostname `light`)

| | |
|---|---|
| repo | `C:\Users\naimur\onubik-search` |
| data root | `D:\onubik\data` (catalog.sqlite, index/, packs/, fst/, CURRENT) |
| server | `onubik.exe --data D:\onubik\data serve --bind 127.0.0.1:8080` |
| scheduled task that runs it | `OnubikServe2` |
| report output dir | `D:\onubik\report` |
| RAMMap | `D:\onubik\tools\RAMMap\RAMMap64.exe` |
| diskspd | `D:\onubik\tools\diskspd\amd64\diskspd.exe` |
| python | via `pyenv which python` (3.12.2) |

Corpus currently indexed: **506,501 documents, 5,276,798 chunks, 1,533,894 dictionary
terms**; 1,668 MB Tantivy index, 4,613 MB catalog, 1,608 MB packfiles. Machine has
13.9 GB RAM, 8 cores.

## Reuse this harness — do not rewrite it

`bench/cache/` already contains working, tested measurement code. Use it.

- `winio.py` — `Process` (GetProcessIoCounters: reads the engine *asks for*),
  `Disk` (PDH `\PhysicalDisk(0 D:)`: reads that *reach the platter*), `Gauge`
  (standby-list size), `delta()`.
- `measure.py` — modes `warm`, `repeat`, `firsttouch`, `cold`, `restart`.
  `python measure.py <queries.json> <mode> <out.json> [limit]`
  Env: `ONUBIK_BASE`, `ONUBIK_RAMMAP`, `ONUBIK_RAMMAP_FLAG`, `ONUBIK_RESTART`,
  `ONUBIK_REPEATS`.
- `gen_queries.py` — `python gen_queries.py <catalog.sqlite> <out.json> <per-lang> [seed] [skip]`
  Emits categories: title, pair, phrase, single, typo, banglish, nonsense.
- `stats.py` — `percentile`, `summary`, `group`, `histogram`, `ram_share`, `amplification`.
- `chart.py` — `tile`, `bar_rows`, `stacked_rows`, `grouped_bars`, `line_chart`, `table`,
  `legend`. Plain SVG and divs, no libraries. Keep using it.

Raw JSON from the previous (1,722-query) run is in `bench/cache-data/` as a reference
for the data shapes.

## The five traps I already fell into — do not repeat them

1. **`RAMMap -Ew` does NOT empty the file cache.** It empties *working sets*. The flag
   that empties the standby list is **`-Et`**. Measured: `-Ew` moved the standby list
   7,173 MB → 7,300 MB (no effect); `-Et` moved it 6,866 MB → 10 MB. Using `-Ew`
   produces warm numbers labelled as cold, and nothing in the output reveals it.
2. **Verify the cache was actually cold.** Record the standby-list size at the moment of
   every cold reading and assert it is under ~500 MB. `measure.py` already stores
   `standby_before` / `standby_after` per row.
3. **A warm sweep poisons every later cold experiment.** Sweeping the query set pulls the
   whole working set into a 7.4 GB standby cache. Cold runs must use a query set
   **disjoint** from every earlier pass (`gen_queries.py` takes a seed and a skip offset)
   and should run first.
4. **Run `measure.py` without python's `-I` flag** — `-I` strips the script's directory
   from `sys.path` and the `import winio` fails.
5. **PhysicalDisk counters are system-wide and include OS readahead**, so physical reads
   can exceed the engine's logical reads (measured 212 physical for 141 logical on a cold
   query). Report the ratio honestly; do not compute a negative hit rate.

Also, for long jobs over SSH: run them as SYSTEM scheduled tasks with
`Start-Process -RedirectStandardOutput`, not `cmd /c "... > log"` — the latter deadlocks
once the 8 KB stdout buffer fills and looks exactly like a slow disk.

## The experiments

10,000 queries total. Both languages. Suggested split — adjust if you have a better
reason, but say so:

| # | experiment | n | what it isolates |
|---|---|---|---|
| 1 | first touch + 6 repeats, cache emptied per query | 500 × 6 | the cold→warm curve |
| 2 | cold sweep, disjoint set, cache emptied once at the start | 4,000 | first-ask distribution |
| 3 | warm sweep, same 4,000 asked again | 4,000 | cached distribution |
| 4 | restart + cold | 200 | in-process vs OS cache |
| 5 | concurrency: 1, 2, 4, 8 simultaneous clients | 300 each | does queueing help a seek-bound load |
| 6 | diskspd baseline: random 4K at QD 1/4/16, sequential 1M | — | device ceiling |

Experiment 5 is new and the one I most want: a single search is a chain of dependent
seeks, so the drive never gets a queue. Parallel clients might reorder seeks and raise
throughput — my QD1 vs QD16 diskspd numbers (165 vs 355 IOPS) suggest up to ~2×.

Per query, record: wall ms, server `took_ms`, `stage_us` breakdown, hit count,
logical reads/bytes, physical reads/bytes, and for cold rows the standby-list size.

## Reference numbers from the 1,722-query run

Sanity-check your results against these; flag any disagreement rather than quietly
differing.

| | |
|---|---|
| cold (verified) p50 | 1,440 ms · p90 2,814 ms · max 4,495 ms |
| partially warm p50 | 257 ms |
| fully cached p50 | 13.4 ms · p99 63 ms |
| reads asked / reaching disk, cold | 141 / 212 |
| reads asked / reaching disk, warm | 181 / 0.0 |
| Bangla vs English, cold p50 | 175 ms vs 316 ms |
| Bangla vs English, cached p50 | 12.4 ms vs 14.5 ms |
| device: random 4K QD1 | 0.65 MiB/s, 165 IOPS |
| device: sequential 1M | 182.83 MiB/s |

## Files to create or change

**Please touch exactly these, so the diff is easy to review:**

- `bench/cache/suite10k.py` — new. Drives all six experiments, writes one JSON per
  experiment into the output directory.
- `bench/cache/render10k.py` — new. Reads that directory, writes a single
  self-contained HTML file. Charts and tables only.
- `bench/cache/chart.py` — extend if you need new chart types. Do not remove what is
  there.
- `bench/cache/stats.py` — extend if you need new reductions.
- `bench/report-10k.html` — new, the rendered report.
- `bench/cache-data-10k/` — new, the raw JSON.
- `bench/README.md` — add a short usage block for the two new scripts.

**Do not modify:** anything under `src/`, `bench/report.html`, `bench/report.json`,
`bench/run.py`, `bench/render.py`, `bench/queries.json`, `bench/cache-data/`,
`bench/cache/measure.py`, `bench/cache/winio.py`, `bench/cache/gen_queries.py`.
If you believe one of those needs to change, stop and say why instead.

## Report requirements

Single self-contained HTML file, no external JS or CSS, no CDN.

- Light and dark mode via CSS custom properties, both explicitly chosen (not an
  automatic inversion); give `body` an explicit background.
- Palette: `#2a78d6`, `#eb6834`, `#1baf7a`, `#eda100` (light) /
  `#3987e5`, `#d95926`, `#199e70`, `#c98500` (dark). Already validated for
  colour-blind separation — use them in this order, do not cycle or substitute.
- A legend whenever there are two or more series; direct labels where they fit.
- Works at phone width, 16px side gutters, no horizontal page scroll.
- Every chart's underlying numbers also available as a table.
- Tabular figures for all numeric columns.

## When you are done

Commit with a message naming each file added or changed, so I can see the scope from
`git log --stat` alone. Run the suite on the Windows machine against the live server,
not on synthetic data, and state the wall-clock time the full 10,000 queries took.
