# 10 — Roadmap

Each phase has a **measurable exit gate**. A phase is not done because the code exists; it is
done when the gate passes. Durations assume evenings/weekends, not full days.

## Status, 2026-11-29

An MVP vertical slice is **built and working**: ingest → store → index → search → web UI →
cached view, over Bangla Wikipedia, with spelling correction and Banglish transliteration.
89 unit tests pass. See the repository `README.md` for how to run it, and D-22…D-24 plus the
lessons section in [decisions.md](decisions.md) for what the build taught.

Phases below are marked against that MVP. The phase gates are unchanged — in particular
**Phase 6's evaluation harness is the most important thing not yet built.**

| Phase | State |
|-------|-------|
| 0 Skeleton | partial — `doctor` and tracing exist; no CI matrix yet |
| 1 Storage | **done** — packfiles, catalog, resumable checkpointed ingest (resume verified by surviving two real crashes) |
| 2 Text pipeline | **done** — pure-Rust segmentation, Bangla light stemmer, `।` sentence splitting, phonetic key, transliteration, weighted grapheme distance |
| 3 Ingest + pilot | **done** — Bangla Wikipedia adapter, chunking, dedupe, generation manifest; measurements recorded |
| 4 Search path | **done** — operator parsing, BM25F, collapse, exact-title promotion, snippets from packfile byte ranges |
| 5 API/UI/cache view | **done** — axum + server-rendered UI, cached snapshots, `?view=chunks|terms|raw` |
| 6 Relevance & eval | **not started — do this next** |
| 7 Spelling & suggest | mostly done — terms+phonetic FSTs, correction, Banglish, autocomplete; bigram context model still missing |
| 8 Scale-up | not started (needs the Windows box and the English corpora) |
| 9 Hardening | partial — panic guards, CSP, sanitised cache view; no load shedding or rollback drill |
| 10 Write-up | notes accumulating in [blog-notes.md](blog-notes.md) |

## Phase 0 — Skeleton & measurement harness

- Cargo workspace with the 13 crates from [02](02-architecture.md), all empty but wired.
- `onubik-cli` with stub subcommands; `onubik doctor` implemented for real (disk headroom, free
  space, ulimit, swap, ICU linkage, Spotlight exclusion check).
- `tracing` + `/metrics` scaffolding; `criterion` bench crate.
- Data directory created as `data/onubik.noindex/`, Time Machine excluded.
- CI **two-target matrix** from the start: `macos-latest` + `windows-latest` run the full test
  suite; clippy/fmt/`cargo deny` on ubuntu. See [13](13-deployment-windows.md).
- `.gitattributes` with `* text=auto eol=lf` before the first fixture exists, or CRLF will break
  every golden snapshot later.
- Dependency audit against the no-C++ rule; nothing requiring `pkg-config`.

**Gate:** `onubik doctor` prints a correct machine report on **both** macOS and Windows, and
fails cleanly when free space is below the headroom rule. The Windows CI job is green.

## Phase 1 — Storage layer

- Packfile writer/reader: append, seal at 1 GiB, single-frame zstd, `(pack_id, offset, len)`.
- SQLite catalog with the full DDL from [03](03-data-model.md) plus migrations.
- `ingest_checkpoint` resume logic.
- Round-trip and crash-injection tests.

**Gate:** write 1 GB of synthetic documents, kill the process mid-ingest three times at random
points, resume, and end with exactly the right number of rows and byte-identical blobs.

## Phase 2 — Text pipeline

- `onubik-text`: normalize, sentence split (Bangla `।`), ICU segmentation, script tagging,
  English Snowball, Bangla light stemmer, grapheme utilities, phonetic key, transliteration table.
- Golden/property test suite from [04](04-text-pipeline.md).
- Pure-Rust segmentation per D-16; no ICU. Benchmark segmentation throughput on both targets.

**Gate:** index/query symmetry property passes; 100-case golden tokenization snapshot reviewed
by hand for both languages; `normalize` idempotence proven by `proptest`.

## Phase 3 — Ingest + pilot index

- Two adapters: Bangla Wikipedia and one BEIR/MIRACL set.
- Markdown normalization, heading-aware chunking, link extraction, content hash + SimHash dedupe.
- Tantivy schema, `mixed`/`minimal` analyzers, 8 shards, generation manifest, atomic swap.
- Index 200k documents.

- Deterministic corpus tiers (`hash(doc_id) % 1000 < cutoff`) for the 10/20/30/50 GB Mac runs.

**Gate — the most important number in this project:** a measured table of bytes per document,
bytes per chunk, index/pack/catalog split, build throughput (docs/s, MB/s) and peak memory, per
language, with `space_usage()` broken down per field. Corpus size for Phase 8 is chosen from this
table and written into [decisions.md](decisions.md).

**Second gate — index portability:** build a 10k-document index on the Mac, copy it to the
Windows box, run the same smoke queries on both, and assert identical result IDs and scores.
This is assumed to work; prove it before building anything large on the wrong machine.

## Phase 4 — Search path

- Query operator parser; query planner; scatter-gather with per-shard deadlines and a `degraded`
  flag; collapse by `doc_id64`; BM25F field boosts.
- Snippet generation from packfile byte ranges with offset-accurate highlighting.
- `onubik search` CLI returning JSON.

**Gate:** 40 hand-written smoke queries (both languages) return sensible top-3 as `insta`
snapshots; p95 under 50 ms warm on the pilot index; snippet highlights verified correct on
stemmed Bangla matches.

## Phase 5 — API, UI and cache view

- axum: `/search`, `/suggest`, `/cache/{doc_id}`, `/explain`, `/healthz`, `/metrics`.
- Server-rendered UI + htmx: search box, results with source link + breadcrumb + snippet, cached
  link, pagination, filters.
- Cache view with provenance banner, highlighting, `?chunk=`, `?view=chunks|terms|raw`,
  sanitization and CSP per [07](07-cache-view.md).
- `?explain=1` debug view.

**Gate:** you can search in Bangla, click a result, click **Cached**, land on the highlighted
section, see the attribution line, and read the exact term list the analyzer produced — all in
the browser.

## Phase 6 — Relevance & evaluation

- `onubik-eval`: qrels loader, nDCG@10 / MRR / Recall@100, `eval_run` persistence, `--gate`.
- Index the judged sets; produce your first score against **published BM25 baselines**.
- Reranker trait + hand-tuned linear model with the features from [06](06-relevance-and-eval.md).
- Tune field weights, proximity, static rank, dedupe collapsing and site diversity — each change
  defended by an `eval_run` row.

**Gate:** nDCG@10 on MIRACL-bn within striking distance of the published BM25 baseline (and the
gap explained if not); regression gate wired into CI; an `eval_run` history showing which changes
helped and by how much.

## Phase 7 — Spelling, suggestions, Banglish

- FST builders (`terms`, `phonetic`, `bigram`, `suggest`) as a generation side-product.
- Candidate generation (Levenshtein over FST, phonetic buckets, split/join, transliteration).
- Noisy-channel scoring with weighted grapheme edit distance and the Bangla confusion table.
- UI modes: auto-correct / did-you-mean / nothing, with `nocorrect=1` escape hatch.
- Autocomplete endpoint with a 5 ms budget.

**Gate:** typo fixtures (200 pairs/language) score ≥ 90% top-1 correction; must-not-correct
fixture scores 100% (no false corrections); `amar sonar bangla` finds `আমার সোনার বাংলা`;
suggest p99 under 3 ms.

## Phase 8 — Scale-up run (on the Windows box)

- Windows host prepared per the setup sheet in [13](13-deployment-windows.md): Defender and
  Windows Search exclusions, long paths, disk spin-down disabled, high-performance power plan.
- Remaining adapters; ingest to the corpus size Phase 3 justified, on the SSD tier.
- Force-merge to 1–2 segments per shard before serving; HDD holds downloads, retired
  generations and the packfile backup.
- Monitor disk against the headroom rule — **on Windows, a retired generation's mmapped files
  cannot be deleted until every searcher closes**, so headroom must assume it is still there.
- Re-run the full benchmark sweep natively: Ryzen/x86_64 numbers do not follow from M2 numbers.
- Full benchmark sweep: warm/cold, p50/p95/p99 per stage, index size breakdown, build throughput,
  memory, all recorded.

**Gate:** steady-state footprint within the 90 GB cap with merge headroom intact; p95 still under
50 ms warm at full size; a complete, reproducible benchmark table.

## Phase 9 — Hardening & the scale story

- Load shedding, timeouts, concurrency caps, query-expansion caps.
- Query/click logging in use for autocomplete weights.
- Rollback drill: build a deliberately worse generation, detect it via the gate, roll back.
- Write the object-storage `Directory` spike (not production — just enough to prove the seam
  holds and to measure a range-request query).

**Gate:** the rollback drill works end to end, and the spike demonstrates a query served from
object storage, with numbers.

## Phase 10 — Write-up

See [blog-notes.md](blog-notes.md). Not before Phase 8, because the whole value of the post is
the measurements.

## Ordering notes

- Phase 6 (eval) deliberately precedes Phase 7 (spelling) — spelling changes relevance, and you
  want the ruler before you move the thing being measured.
- Phase 3's gate is a *measurement*, not a feature. Resist skipping it; every disk and time
  estimate downstream depends on it.
- The cache view (Phase 5) lands before relevance work because `?view=terms` and `?view=chunks`
  are the debugging tools for Phases 6 and 7.
