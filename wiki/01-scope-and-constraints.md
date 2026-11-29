# 01 — Scope & Constraints

## Goal

One binary set that serves Bangla and English full-text search over a locally indexed corpus
of downloaded open documents, with:

- sub-50 ms p95 warm query latency at 10 results
- clickable, correct source links on every result
- a Google-style **cached snapshot view** of the stored document, highlighted, deep-linked
  to the chunk that matched
- **"Did you mean"** spelling correction in both Bangla and English, including Banglish
  (Latin-typed Bangla) input
- a relevance score that is *measured* against human judgments, not asserted

## Non-goals (v1)

- No indexing of personal/local files. The corpus is downloaded open datasets.
- No web crawler. Documents arrive as dataset dumps with their source URL attached.
- No embeddings / vector search in v1. The interface for a second-stage reranker exists; the
  model behind it starts simple. 8 GB RAM cannot hold an ANN graph over tens of millions of
  chunks, and pretending otherwise would wreck the latency story.
- No distributed deployment in v1 — but no code that *blocks* it. See [08](08-scaling-path.md).
- No authentication, multi-tenancy, or write API.

## Measured hardware — development machine (2026-11-29)

| Property | Value |
|----------|-------|
| Machine | `Mac14,7` (MacBook Pro 13", Apple M2) |
| Cores | 8 (4 performance + 4 efficiency) |
| RAM | 8 GB |
| Disk | 460 GB APFS, **170 GB free** |
| Swap | 5.0 GB total, **3.8 GB already in use** |
| Toolchain | rustc/cargo 1.96.0, Homebrew 7.0.15, Python 3.9.6, jq |

Two facts dominate every decision in this wiki:

**RAM is the binding constraint, not disk.** 8 GB with swap already 75% consumed means the
index will be far larger than page cache. Search will therefore be *disk-latency bound on cold
terms*, and every design choice that shrinks bytes-touched-per-query is worth more than one
that saves CPU. This is why body text is kept out of the index, why top-k (block-max WAND) is
mandatory rather than optional, and why unbounded fuzzy/wildcard expansion is banned from the
hot path.

**Merges need headroom.** A Tantivy merge can transiently need free space comparable to the
segments being merged. Running the disk to the edge risks a failed build, not a slow one.

## Deployment machine (Windows / Ryzen 5)

Production is a different machine, and the full plan for it is in
[13-deployment-windows.md](13-deployment-windows.md).

| Property | Value |
|----------|-------|
| CPU | AMD Ryzen 5, x86_64 |
| RAM | **8 GB** now, 16 GB planned |
| Fast storage | SSD, 100 GB+ free — holds index, FSTs, catalog, packs |
| Bulk storage | internal SATA HDD — downloads, archives, retired generations, backups |
| Role | serves the full corpus; the Mac serves 10/20/30/50 GB test tiers |

Two consequences for this document:

- **RAM is 8 GB on both machines**, so every constraint derived above holds unchanged on
  production. Dev/prod parity on the binding constraint is luck, but it is useful luck.
- **The index never touches the HDD.** A 10 ms seek per random index read would have made the
  latency budget below unreachable; the SSD tier is what preserves it. The HDD carries only
  sequential work.

## Disk budget — development machine

Production's budget differs (75 GB usable SSD) and is derived in
[13-deployment-windows.md](13-deployment-windows.md).

```
170 GB free
 -30 GB  OS growth, swap expansion, Xcode/brew, normal life
 -50 GB  merge + rebuild headroom (a new index generation can coexist with the live one)
─────────
  90 GB  hard cap for everything Onubik owns
```

Within the 90 GB cap, the steady-state target is **≤ 60 GB**, split roughly:

| Component | Target | Notes |
|-----------|--------|-------|
| Blob packfiles (document bodies, zstd) | ~30 GB | the single copy of text; feeds snippets + cache view |
| Tantivy index (all shards) | ~25 GB | postings + positions + term dict + columnar; no stored bodies |
| SQLite catalog | ~2 GB | one row per document + one per chunk + link rows |
| Spell/suggest FSTs | ~1 GB | term dict, phonetic map, bigrams, autocomplete |
| Working / staging | remainder | downloads are deleted after ingest |

### Capacity model (to be replaced by pilot measurements)

Let `R` = raw UTF-8 text bytes of the corpus after cleaning.

- blobs ≈ `0.25 R` to `0.33 R` (zstd-19 on prose; Bangla compresses worse than English because
  UTF-8 Bengali is 3 bytes/char — expect the ratio at the high end for Bangla)
- index ≈ `0.30 R` to `0.50 R` with positions enabled (phrase search needs positions; they are
  roughly half the index)
- catalog ≈ 400 B/document + 120 B/chunk + 80 B/link

So total ≈ `0.6 R` … `0.85 R`, giving a first guess of **R ≈ 70–90 GB raw text** inside a 60 GB
steady-state target. Treat that as a hypothesis with a wide error bar. The Phase-1 gate is a
200k-document pilot that measures real bytes-per-document, and corpus size is chosen from the
measurement, not from this table. Record the result in [decisions.md](decisions.md).

### Headroom rule

Before any merge or index build: refuse to start if free space `< 2 ×` the size of the inputs
being merged. A pre-flight check in the build command, not a convention.

## Latency budget

Target per query, 10 results, warm page cache:

| Stage | Budget |
|-------|--------|
| HTTP + parse + normalize + script detect | 2 ms |
| spell/suggest lookup (FST) | 2 ms |
| stage-1 retrieval per shard (block-max WAND, top 1000) | 10 ms |
| merge shard results + collapse to one per document | 2 ms |
| stage-2 rerank of top 100 (feature fetch from columnar + catalog) | 8 ms |
| snippet generation (10 packfile reads + highlight) | 8 ms |
| render | 3 ms |
| **p95 total** | **≤ 50 ms** |
| p99 total | ≤ 120 ms |
| cold (page-cache miss on postings) | ≤ 400 ms, tracked separately |

Every stage is timed separately and exported as a histogram from day one
([09](09-ops-and-quality.md)). A single end-to-end number hides which stage regressed.

## Decided for v1

| Question | Choice |
|----------|--------|
| Corpus | downloaded open datasets, normalized to markdown ([12](12-data-sources.md)) |
| Surface | Rust axum JSON API + server-rendered HTML UI (+htmx), no JS build step |
| Ranking | lexical BM25F + proximity + static rank, with a reranker trait in place |
| Index location (dev) | internal SSD, 90 GB hard cap |
| Index location (prod) | SSD only; HDD for downloads, archives and backups |
| Word segmentation | pure Rust, no ICU4C — portability to Windows MSVC decides it |
| Dev corpus tiers | deterministic 10 / 20 / 30 / 50 GB subsets of the same corpus |
