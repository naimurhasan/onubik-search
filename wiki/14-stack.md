# 14 — Chosen Stack

Versions verified on crates.io **2026-11-29**. Pin exact versions in `Cargo.toml`; this table is
the rationale, not the lockfile.

Every entry obeys D-17: **no C++ dependencies, C only if the crate vendors its source and builds
through `cc` on MSVC.** That rule is what makes `cargo build` work identically on the M2 Mac and
the Ryzen/Windows box with no system libraries and no second package manager.

## Core

| Role | Choice | Version | Why this one |
|------|--------|---------|--------------|
| Language | **Rust** | 1.96.0 | installed on the Mac; `x86_64-pc-windows-msvc` on the target |
| Search index | **tantivy** | 0.27.0 | BM25, block-max WAND top-k, FST term dictionary, columnar fast fields, immutable segments, and the `Directory` trait that is the seam to object storage. Pure Rust |
| FSTs | **fst** | 0.4.7 | spelling dictionary, phonetic map, bigrams, autocomplete — plus Levenshtein automata for fuzzy candidates |
| Async runtime | **tokio** | 1.54.1 | the API; shard search runs on its blocking pool |
| Data parallelism | **rayon** | 1.12.0 | ingest, shard scatter-gather, snippet generation |

## Storage

| Role | Choice | Version | Why |
|------|--------|---------|-----|
| Catalog | **rusqlite** (`bundled`) | 0.43.0 | SQLite vendored and `cc`-built — no system lib. WAL mode, Postgres-portable DDL ([03](03-data-model.md)) |
| Compression | **zstd** | 0.14.5 | vendors libzstd; per-record frames give O(1) random access into packfiles |
| Hashing | **blake3** | 1.8.8 | `doc_id`, content hashes; fast enough to hash the whole corpus |
| Near-duplicate | **hand-written SimHash** | — | no maintained crate worth depending on; ~30 lines of shingle hashing over blake3 |
| KV (deferred) | **redb** / **fjall** | 5.0.0 / 3.1.13 | pure-Rust options behind the `Catalog` trait if SQLite's hot path ever measures badly. Not v1 |

## Text

| Role | Choice | Version | Why |
|------|--------|---------|-----|
| Word segmentation | **unicode-segmentation** | 1.13.3 | UAX#29 boundaries + a Bengali rule table. Replaces ICU4C per D-16 — pure Rust, portable, readable |
| Grapheme clusters | **unicode-segmentation** | 1.13.3 | the correct unit for Bangla edit distance; code points are wrong for conjuncts |
| English stemming | **rust-stemmers** | 1.2.0 | Snowball, pure Rust |
| Bangla stemming | **hand-written light stemmer** | — | none exists; table-driven suffix stripper tuned against nDCG ([04](04-text-pipeline.md)) |
| Bangla phonetics + transliteration | **hand-written** | — | ~80 lines each, table-driven; nothing off the shelf ([05](05-spell-and-suggest.md)) |
| Edit distance | **strsim** | 0.11.1 | baseline; the weighted grapheme variant is ours |
| Language detection | **whatlang** | 0.18.0 | pure Rust, per-chunk detection |
| Markdown | **pulldown-cmark** | 0.13.6 | fast, offset-preserving — which the highlighter depends on |

## Serving

| Role | Choice | Version | Why |
|------|--------|---------|-----|
| HTTP | **axum** | 0.8.9 | tokio-native, no surprises |
| Templates | **askama** or **maud** | 0.16.1 / 0.27.0 | compile-time checked server-rendered HTML; pick one in Phase 5 |
| Frontend interactivity | **htmx** (vendored JS, one file) | — | search-as-you-type and suggest with no build step, per D-03 |
| HTML sanitization | **ammonia** | 4.2.5 | strict allowlist for the cache view — the one genuinely dangerous surface ([07](07-cache-view.md)) |
| CLI | **clap** | 4.6.10 | `fetch / ingest / build / serve / search / eval / bench / doctor` |
| Serialization | **serde** | 1.0.229 | — |

## Observability & quality

| Role | Choice | Version |
|------|--------|---------|
| Tracing | **tracing** | 0.1.44 |
| Metrics | **metrics-exporter-prometheus** | 0.18.3 |
| Snapshot tests | **insta** | 1.49.0 |
| Property tests | **proptest** | 1.12.0 |
| Micro-benchmarks | **criterion** | 0.8.2 |
| HTTP load | **oha** or **wrk** | external binary |
| Supply chain | **cargo-deny** | external, in CI |
| Fuzzing | **cargo-fuzz** | external; markdown, HTML and query parsers |

## Deliberately rejected

| Rejected | Instead | Reason |
|----------|---------|--------|
| **Elasticsearch / OpenSearch** | tantivy | the JVM will not share 8 GB with the page cache, and the point is to build the engine |
| **Meilisearch** | tantivy | optimises instant-search UX, not corpus-scale control |
| **ICU4C** (`tantivy-analysis-contrib`) | unicode-segmentation + rules | C++ system library; vcpkg on Windows, keg-only on macOS. D-16 |
| **RocksDB** | SQLite, then redb/fjall | C++ dependency. D-17 |
| **Postgres** (now) | SQLite | zero-ops at this size; the DDL already ports. D-10 |
| **Next.js / React frontend** | server-rendered HTML + htmx | keeps the whole latency budget in one process. D-03 |
| **Embedding model + HNSW** (usearch 2.26.6, hnsw_rs) | reranker trait, lexical v1 | 8 GB RAM cannot hold an ANN graph at corpus scale. D-04 — attaches later via the trait |
| **Docker Desktop on Windows** | single static binary + NSSM/`sc.exe` | WSL2's VM takes 3–4 GB of the 8 GB that page cache needs, VM-serviced mmap faults, double caching, and it would not help the 40–60 GB data transfer anyway. D-21, reasoned out in [13](13-deployment-windows.md) |
| **Python for the engine** | Rust | it stays useful for dataset conversion only, in a venv, never on the query path |

## Platform & tooling

| Role | Choice |
|------|--------|
| Dev machine | macOS 24.3, M2, aarch64 |
| Deployment target | Windows, Ryzen 5, `x86_64-pc-windows-msvc` |
| Windows prerequisite | VS Build Tools "Desktop development with C++" — install **before** rustup |
| Service wrapper | NSSM, `sc.exe` or Task Scheduler |
| Downloads | aria2c (resumable) |
| CI | GitHub Actions matrix: `macos-latest` + `windows-latest` full suite, ubuntu for lint |
| Evaluation data | MIRACL-bn, Mr. TyDi-bn, BEIR subsets ([12](12-data-sources.md)) |

## The shape of it

Roughly 20 dependencies, all pure Rust except two that vendor their C source. Everything
language-specific for Bangla — segmentation rules, light stemmer, phonetic key, transliteration,
weighted grapheme edit distance — is hand-written, because none of it exists off the shelf. That
is also where the interesting engineering in this project lives.
