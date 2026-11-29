# 09 — Ops, Quality & macOS Realities

## Observability from day one

Not "later, when it's slow". A search engine without per-stage timings is a search engine you
cannot optimise, and the numbers are also the blog post.

- **`tracing`** with one span per pipeline stage (`normalize`, `correct`, `plan`, `retrieve`,
  `collapse`, `rerank`, `snippet`, `render`) and the shard id on retrieval spans.
- **Prometheus `/metrics`** via `metrics-exporter-prometheus`:
  histograms per stage, counters for zero-result / corrected / degraded queries, gauges for
  index generation, segment count, open searchers, cache hit rate.
- **Slow-query log**: anything over p99 target gets its full span tree written to disk with the
  query, generation and candidate counts.
- **`query_log` / `click_log`** ([03](03-data-model.md)) are product telemetry, not analytics
  vanity: they train spelling ranking, autocomplete weights and the reranker.
- **`onubik doctor`**: one command that checks free disk against the headroom rule, verifies
  `CURRENT` points at a complete generation, confirms every shard opens, every FST loads, catalog
  and index doc counts agree, and prints bytes-per-document. Run it before and after every build.

Measure p50/p95/p99, never averages, and always say whether the page cache was warm. An average
latency on a mmap-backed index over 8 GB of RAM is a meaningless number.

## Testing strategy

| Layer | Approach |
|-------|----------|
| `onubik-text` | property tests (idempotence, offset integrity) + `insta` golden snapshots per language |
| `onubik-spell` | fixture tables: typo→correction, banglish→bangla, must-not-correct |
| `onubik-store` | round-trip packfile write/read, crash-injection on ingest resume, catalog migration tests |
| `onubik-index` | build a 1k-document fixture index in `tempfile`, assert schema and space usage |
| `onubik-query` | parser snapshots for every operator and every malformed input |
| `onubik-rank` | ranking snapshots: 40 smoke queries → expected top-3 doc ids |
| `onubik-eval` | metric functions verified against hand-computed nDCG examples |
| end-to-end | spin the API over the fixture index, assert search/suggest/cache responses |
| fuzz | `cargo fuzz` on the markdown/HTML parsers and the query parser |
| bench | `criterion` for pure functions, `oha`/`wrk` for the HTTP path, fixed query set |

Two tests that are unusual and high-value: the **index/query symmetry property**
([04](04-text-pipeline.md)) and the **nDCG regression gate** ([06](06-relevance-and-eval.md)).

## Build-time discipline

- **Pre-flight disk check** before build or merge: refuse if free space < 2× inputs. A failed
  merge with a full disk is the worst outcome available.
- **Resumable ingest** via `ingest_checkpoint`, committed in the same transaction as the batch.
- **Bounded memory**: explicit per-writer heap budget, concurrent-writer cap, and a watchdog that
  logs when `vm.swapusage` grows during a build. With 3.8 GB of swap already in use, an
  unbounded build will thrash rather than fail cleanly.
- **Deterministic rebuilds**: same packs + same code + same config ⇒ identical doc counts and
  comparable space usage. Without it, relevance regressions cannot be bisected.
- **Never benchmark during a merge.** `onubik doctor` reports pending merges; the bench harness
  refuses to run while any are outstanding.

## macOS-specific gotchas

Windows deployment gotchas are in [13-deployment-windows.md](13-deployment-windows.md); the
macOS ones below apply to the development machine.

These are real, cost hours, and are not in any generic tutorial:

1. **Spotlight will index your index.** `mdworker` crawling a 60 GB Tantivy directory burns CPU,
   I/O and battery, and pollutes your benchmarks. Fix: name the data directory with a
   **`.noindex` suffix** (`data/onubik.noindex/`), which Spotlight skips by convention. Belt and
   braces: `mdutil -i off` on the volume is too blunt; prefer the suffix, and verify with
   `mdutil -s` plus checking that `mdfind` returns nothing from the directory.
2. **Time Machine will back up your index.** Exclude it:
   `tmutil addexclusion -p data/onubik.noindex`. Backing up a reproducible, 60 GB derived artifact
   is pure waste, and it competes for the same disk you reserved for merges.
3. **APFS and millions of small files.** Each file costs metadata and 4 KB-granular slack, and
   directory operations degrade. The packfile design in [03](03-data-model.md) exists for this.
4. **Thermal throttling and power.** A 13" M2 throttles under sustained indexing. Benchmarks on
   battery are not comparable to benchmarks on power. Record power state and ambient conditions
   with every benchmark run, or your numbers are noise.
5. **File descriptor limits.** Many shards × many segments × mmap can hit the default `ulimit -n`
   (256 in some shells). Raise it in the launcher and assert it at startup.
6. **`fsync` behaviour and `F_FULLFSYNC`.** macOS `fsync` is weaker than Linux's; SQLite's
   durability on APFS depends on it. For a rebuildable derived store this is acceptable — but
   know it, and never claim durability guarantees you do not have.
7. **No system libraries at all.** ICU4C was dropped (see
   [13-deployment-windows.md](13-deployment-windows.md)), and `zstd`/`rusqlite` vendor their C
   source, so `cargo build` needs nothing from Homebrew. Keep it that way: the first
   `pkg-config` dependency you add is also the first thing that breaks the Windows build.
8. **Python 3.9 is the system Python.** If dataset tooling (`datasets`, `pyarrow`) is needed for
   download/conversion, use a `uv`/`venv` with a modern Python. Do not fight the system one.
9. **Encrypted swap is already 75% full.** Before a long build, close the browser. Unglamorous,
   but on this machine it is the difference between a 40-minute build and a 4-hour one.

## Security

Mostly covered in [07](07-cache-view.md); the engine-side items:

- Decompression limits on every zstd read (bomb protection).
- Size caps per document at ingest; reject and count rather than crash.
- Query parser hardened against pathological input: expansion caps on fuzzy/prefix terms, max
  query length, max clause count, max phrase slop. An unbounded wildcard is a self-inflicted DoS.
- Request timeouts and a concurrency limit on the API; shed load rather than swap.
- Treat every downloaded dataset as untrusted input: extract each into its own directory, never
  run anything from inside it, and never `eval` dataset-provided content.
- No secrets in the repo; nothing in this project needs credentials except optional object
  storage later.

## Licensing and ethics

- Record `licence` and `attribution` per source, and render them in the cache view. Serving a
  stored copy is redistribution; CC BY-SA obliges attribution and share-alike.
- Respect `noarchive` and per-source cache opt-outs.
- Keep a `SOURCES.md` listing every dataset, its licence, its dump date and its URL. If the
  project is ever published, that file is the difference between a demo and a liability.
- Do not redistribute the index or packfiles publicly without checking each source's terms.
