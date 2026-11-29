# 02 — Architecture

## Principle

The write path and the read path share nothing but immutable files and a manifest. Builds
produce a new **index generation**; the serving process swaps to it atomically or keeps serving
the old one. Nothing is ever mutated in place. This is what makes the system safe on a laptop
and unchanged in shape at petabyte scale.

## Layers

```
          ┌──────────────────────────────────────────────────────────┐
 INGEST   │ dataset adapter → clean → markdown → chunk → dedupe      │
          │   (resumable, checkpointed, idempotent per record)       │
          └───────────────┬──────────────────────────┬───────────────┘
                          │                          │
                  bytes   ▼                 metadata ▼
          ┌───────────────────────┐   ┌──────────────────────────────┐
 STORE    │ blob packfiles        │   │ SQLite catalog               │
          │ append-only, zstd     │   │ document / chunk / link /    │
          │ (pack_id, off, len)   │   │ source / pack / generation   │
          └───────────┬───────────┘   └───────────────┬──────────────┘
                      │                              │
                      └──────────────┬───────────────┘
                                     ▼
          ┌──────────────────────────────────────────────────────────┐
 BUILD    │ analyzer → Tantivy writer per shard → seal → manifest    │
          │ side-products: term FST, phonetic FST, bigram FST        │
          └──────────────────────────────┬───────────────────────────┘
                                         ▼  (atomic generation swap)
          ┌──────────────────────────────────────────────────────────┐
 SERVE    │ query pipeline → shard scatter-gather → collapse →       │
          │ rerank → snippet (packfile byte ranges) → render         │
          │ + /suggest  + /cache/{doc}  + /metrics  + /explain       │
          └──────────────────────────────────────────────────────────┘
```

## Query pipeline (read path, in order)

1. **Normalize** the raw query string: Unicode NFC, Bengali digit folding, whitespace, strip
   invisible joiners. Identical function to the one used at index time — shared, pure, tested.
2. **Parse** explicit operators into a structured query: `"exact phrase"`, `-exclude`,
   `site:`, `lang:`, `before:`/`after:`, `intitle:`. Users never see Lucene syntax, and
   unbounded wildcards never reach the index.
3. **Detect script/language** per token, not per query. Bangla queries routinely contain Latin
   product names and digits.
4. **Spell-correct** ([05](05-spell-and-suggest.md)). Produces: corrected query, confidence,
   and a UI mode (`auto-corrected` / `did-you-mean` / `none`).
5. **Plan** the query: which fields, which boosts, which filters, whether to expand Banglish
   transliterations, and the candidate budget.
6. **Retrieve** stage 1: per shard, in parallel, top-N (N≈1000/shard) via block-max WAND, with
   a per-shard deadline. A shard that times out is reported as degraded, not fatal.
7. **Collapse** chunks to one result per document, keeping the best chunk and remembering the
   runners-up (they become the "more sections from this page" affordance).
8. **Rerank** stage 2 over the top ~100: features from columnar fields + catalog, scored by the
   `Reranker` trait.
9. **Snippet**: for the final 10, read the chunk's byte range out of its packfile, split
   sentences, pick the best window, highlight matched terms by re-running the analyzer with
   offsets.
10. **Render**: JSON, or server-rendered HTML with source link, snippet, cache link and
    `?explain=1` debug affordance.

## Crate layout

A Cargo workspace. Logic lives in pure functions with no I/O wherever it can; I/O lives at the
edges in `store`, `index`, `ingest`, `api`.

```
crates/
  onubik-core      domain types (DocId, Doc, Chunk, SourceLink, Lang, Generation) + traits
  onubik-text      PURE: normalize, segment, stem, sentence-split, phonetic key, transliterate
  onubik-store     packfile writer/reader + SQLite catalog + migrations
  onubik-index     Tantivy schema, analyzer registration, writer, merge policy, manifest
  onubik-query     operator parsing, query planning, rewriting
  onubik-rank      scoring features + Reranker trait + linear/hand-tuned impl
  onubik-spell     term/phonetic/bigram FST build + candidate generation + noisy-channel scoring
  onubik-snippet   byte-range fetch, sentence selection, offset-accurate highlighting
  onubik-ingest    one adapter module per dataset, all producing onubik_core::Doc
  onubik-api       axum handlers: /search /suggest /cache /explain /healthz /metrics
  onubik-web       askama (or maud) templates + htmx, server-rendered
  onubik-eval      qrels loading, nDCG/MRR/recall, latency harness, regression gate
  onubik-cli       subcommands: fetch / ingest / build / serve / search / eval / bench / doctor
```

One rule above all of them, because the deployment target is Windows MSVC: **no C++
dependencies, and C dependencies only if the crate vendors its source and builds through `cc`.**
That single rule is what keeps `cargo build` working identically on both machines, and it is why
ICU4C is out — see [13-deployment-windows.md](13-deployment-windows.md).

Rules that keep this honest:

- `onubik-text` has no dependency on Tantivy, SQLite, or tokio. It is a library of pure
  functions over `&str`, which is exactly what makes the Bangla pipeline testable and the
  index/query symmetry provable.
- Nothing outside `onubik-index` names `MmapDirectory`. Tantivy's `Directory` trait is the
  seam that later allows object storage — hiding it behind one module is the difference
  between a weekend port and a rewrite.
- Nothing outside `onubik-store` writes SQL or touches a pack file.
- `Reranker`, `Suggester`, `BlobStore`, `Catalog` are traits in `onubik-core`. Every one of
  them has a trivial in-memory implementation used by tests.

## Index generations and atomic swap

```
data/onubik.noindex/
  catalog.sqlite
  packs/pack-000001.zst … 
  index/
    gen-000007/shard-00/ … shard-07/
    gen-000008/…            (building)
  fst/gen-000007/{terms,phonetic,bigram,suggest}.fst
  CURRENT                   -> "gen-000007"
```

- A build writes into `gen-N+1` while `gen-N` serves traffic.
- When every shard in `gen-N+1` is sealed and its FSTs are built, `CURRENT` is replaced by an
  atomic rename. Readers pick it up on their next generation check.
- `gen-N` is retired, not deleted, until the next successful build — one-command rollback.
- Rebuild from scratch must be reproducible: same packfiles + same code + same config ⇒
  byte-comparable index statistics. Without this, relevance regressions cannot be bisected.

The `.noindex` suffix on the data directory is deliberate: it stops macOS Spotlight from
indexing your search index. See [09](09-ops-and-quality.md).

## Process model

v1 is two binaries over the same directory:

- `onubik build` — one writer, exclusive, batch, nice'd. Memory-capped per shard.
- `onubik serve` — N readers, mmap, read-only, no write locks.

Keeping them as separate processes from the start (instead of one process that does both) is
the thing that makes Stage 2 of [08](08-scaling-path.md) a deployment change rather than a
refactor.

## What runs in parallel, and what does not

- Ingest: parallel per dataset file (rayon), each with its own checkpoint row.
- Build: one Tantivy writer per shard, shards in parallel, but **capped** — on 8 GB RAM the
  limit is memory budget per writer × concurrent writers, not core count. Start with 2 writers
  × 256 MB heap and tune against swap pressure.
- Query: shards in parallel (rayon inside a tokio blocking pool), snippets in parallel.
- Merges: background, but bounded to one at a time on this hardware, and never during a
  benchmark run.
