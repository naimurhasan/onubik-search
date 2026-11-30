# Benchmarks

Two reports live here. Neither overwrites the other.

| file | machine | corpus |
|------|---------|--------|
| `report.json` / `report.html` | MacBook Air M2, 8 GB, SSD | Bangla Wikipedia |
| `report-hdd.json` / `report-hdd.html` | Ryzen 5 3400G, 13.9 GB, 7200 RPM HDD | Bangla, later Bangla + English |

## Running one

The server must already be serving the index you want to measure.

```bash
ONUBIK_LABEL="Onubik — Bangla, HDD" \
ONUBIK_HOST="Ryzen 5 3400G, 13.9 GB RAM, 7200 RPM HDD" \
python3 -I bench/run.py bench/queries.json <data-dir> bench/report-hdd.json
python3 -I bench/render.py bench/report-hdd.json bench/report-hdd.html
```

`ONUBIK_BASE` points at a different host or port (default `http://127.0.0.1:8080`),
and `ONUBIK_REPEATS` changes how many times each query is issued (default 6).

## What the numbers mean

`wall_*` is measured by the client and includes HTTP overhead; `server_ms` is what the
engine reports for itself. `cold_ms` is the first of the repeats, which only means
anything on a machine where the page cache was actually cold — see
`wiki/blog-notes.md` for how to force that with RAMMap on Windows.

Accuracy is graded against an expected top-1 article where one defensibly exists.
Queries with no single right answer are timed but not scored, and counted as
`unjudged`; they are not failures.

## Cache behaviour report

`bench/cache/` measures where a query's bytes come from, not just how long it takes.
`cache-data/` holds the raw JSON from the 30 November run. There is no renderer here
any more — see `bench/cache/PROMPT-10k.md` for the report that replaces it.

```
python bench/cache/gen_queries.py <catalog.sqlite> queries.json <per-lang> [seed] [skip]
python bench/cache/measure.py queries.json <mode> out.json [limit]
```

Modes: `warm` (one pass), `repeat` (N asks in a row), `firsttouch` (empty the file
cache, then N asks), `cold`, `restart` (restart the server too).

Two things this harness exists to get right:

- **Emptying the file cache must be verified, not assumed.** RAMMap's `-Ew` empties
  working sets and leaves the page cache untouched; **`-Et`** is the flag that empties
  the standby list. Every cold reading records the standby-list size at the moment of
  measurement so the report can prove it. An earlier version used `-Ew` and reported
  warm numbers as cold.
- **Cold runs need queries no earlier pass has touched.** `gen_queries.py` takes a seed
  and an offset so a second, disjoint set can be generated from the same corpus.

On Windows, run `measure.py` without `-I` — it imports `winio` from its own directory.
Physical read counts come from PDH `\PhysicalDisk` counters, which are system-wide, and
can exceed the process's logical reads because the OS reads ahead.

### 10,000-query suite (`suite10k.py` / `render10k.py`)

Run from an elevated (Administrator) shell on Windows against the live server:

```powershell
python bench/cache/suite10k.py --out bench/cache-data-10k
python bench/cache/render10k.py bench/cache-data-10k bench/report-10k.html
```

`suite10k.py` generates disjoint Bangla + English query sets, runs all six experiments
(cold-to-warm, cold sweep, warm sweep, restart+cold, concurrency 1/2/4/8, and `diskspd`),
and asserts `standby_after < 500 MB` on every cold measurement. `render10k.py` emits a
self-contained, charts-and-tables-only HTML report.
