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
