# Onubik Search

A Bangla + English search engine written from scratch in Rust on top of Tantivy.
Indexes open document collections, serves them with BM25F ranking, Google-style
cached snapshots, and spelling correction that understands how Bangla is actually
mistyped — including Banglish (Latin-typed Bangla).

![Search results](docs/images/search.png)

Typing `dhaka` in Latin letters finds ঢাকা, because the transliterator walks the
index's own term dictionary rather than a fixed rule table.

Full design docs live in [`wiki/`](wiki/index.md). Start at
[`wiki/index.md`](wiki/index.md); the glossary in
[`wiki/00-glossary.md`](wiki/00-glossary.md) explains the retrieval jargon.

## Quick start

```bash
cargo build --release

# 1. Download a corpus (Bangla Wikipedia, ~524 MB compressed)
mkdir -p data/onubik.noindex/downloads
curl -L -C - -o data/onubik.noindex/downloads/bnwiki-latest-pages-articles.xml.bz2 \
  https://dumps.wikimedia.org/bnwiki/latest/bnwiki-latest-pages-articles.xml.bz2

# 2. Ingest: wikitext -> markdown -> chunks -> packfiles + catalog
./target/release/onubik ingest \
  --dump data/onubik.noindex/downloads/bnwiki-latest-pages-articles.xml.bz2

# 3. Build the index and the spelling dictionaries
./target/release/onubik build

# 4. Search from the terminal
./target/release/onubik search ঢাকা বিশ্ববিদ্যালয়

# 5. Or serve the web UI
./target/release/onubik serve
# then open http://127.0.0.1:8080
```

Add `--limit 2000` to `ingest` for a fast trial run, and `--data <dir>` to any
command to use a different data directory.

## Measured

### Bilingual corpus, Ryzen 5 / 8 GB / 7200rpm SATA HDD

| | |
|---|---|
| documents | **506,501** — 314,172 English, 192,329 Bangla |
| chunks | 5,276,798 |
| stores on disk | 7.7 GB (catalog 4.6 GB, packfiles 1.6 GB, index 1.6 GB) |
| ingest, Bangla | 879 docs/s after seven fixes, from 652 |
| index build | 24m34s for 506,501 documents |
| **query, fully cached** | **p50 13.4 ms, p99 63 ms** |
| query, partly warm | p50 257 ms |
| **query, genuinely cold** | **p50 1,440 ms, p90 2,814 ms** |

That last row is the interesting one, and it is why this project is as much about
disks as about retrieval. The same query doing the same work costs **100× more**
when nothing is cached, because the disk underneath does 165 random IOPS (0.65
MB/s) but 183 MB/s sequentially — a 281× gap. Every significant optimisation here
turned out to be "stop making the disk seek", not "do less work". Seven ingest
fixes, and only one of them was about CPU.

Full methodology and charts: [`bench/report-10k.html`](bench/report-10k.html),
measured over 8,500 queries. The hard-won lesson is recorded in
[`bench/README.md`](bench/README.md): on Windows, `RAMMap -Ew` silently does *not*
empty the file cache, so an entire set of "cold" measurements was invalid and had
to be retracted. Every cold reading now verifies the cache actually dropped.

### Bangla only, 2026-11-29 (M2 MacBook Pro, 8 GB RAM)

| | |
|---|---|
| documents | 192,337 (417 too short, 18 duplicates, **0 unparseable**) |
| chunks | 1,239,011 (6.4 per document) |
| links | 3,348,212 extracted, 1,836,707 resolved internally |
| dictionary terms | 630,490 (df ≥ 2) |
| ingest | 34 min end to end, ~190 docs/s steady state |
| index build | ~4 min |
| **index size** | **358 MB** (1,862 bytes/document, 289 bytes/chunk) |
| packfiles (all document text, zstd-6) | 368 MB |
| SQLite catalog | 2.5 GB — see the caveat below |
| **query latency, warm** | **p50 9.0 ms, p95 13.0 ms** |
| query latency, cold page cache | p50 29 ms, p95 66 ms |
| zero-result rate, 20-query set | 0 / 20 |

Per-stage, representative query: retrieve 2.7 ms, rerank 1.5 ms, snippet 6.3 ms. A Banglish
query that triggers the transliteration beam search costs ~21 ms total.

**The catalog is 7× the size of the text it describes.** The `link` table and its
indexes are 65–85% of it: percent-encoding Bangla costs 9 bytes per character, so
link rows carried 142-byte URLs. `dst_key` is now a bare 15-byte key, and
`onubik compact` rebuilds the table as just `(src_doc_id, dst_doc_id)` once links
are resolved, which cuts the full-English projection from ~150 GB to ~90 GB.
Reasoning in [`wiki/decisions.md`](wiki/decisions.md) (D-25, O-16).

## Commands

| Command | Does |
|---------|------|
| `onubik ingest --dump <file.xml.bz2> [--limit N]` | Streams a Wikipedia dump, converts to markdown, chunks it, stores bodies in packfiles and metadata in SQLite. Resumable — Ctrl-C and run it again |
| `onubik finalize` | Builds the deferred secondary indexes and resolves the link graph into `inlink_count` / `anchor_in`. Run once after the last `ingest` |
| `onubik compact` | Slims the resolved `link` table and vacuums. Terminal: `resolve_links` cannot run afterwards |
| `onubik export --out <file.jsonl>` | Dumps the corpus as JSONL for loading into another engine |
| `onubik build` | Builds a new index generation plus the `terms`/`phonetic` FSTs, then flips `CURRENT` atomically |
| `onubik search <query> [--json] [--limit N]` | Searches from the CLI with per-stage timings |
| `onubik serve [--bind host:port]` | Serves the JSON API and the web UI |
| `onubik doctor` | Reports data root, generation, document/chunk counts, pack size, Spotlight exclusion |

## Query syntax

| Form | Meaning |
|------|---------|
| `ভাষা আন্দোলন` | all terms must match, across title/headings/body/anchor text |
| `"ভাষা আন্দোলন"` | phrase match, with a 2× boost |
| `ঢাকা -কলকাতা` | exclude a term |
| `lang:bn ইতিহাস` | restrict to a language |
| `dhaka` | Banglish — transliterated to ঢাকা when that reading is far more common |
| `ঢকা` | typo — auto-corrected, with "search instead for" always offered |

### Banglish coverage

Transliteration is an FST-guided beam search: at each step it keeps only prefixes that some
indexed term could still continue, so the dictionary acts as the language model and the rule
table can stay loose and ambiguous (`dh` → ঢ *or* ধ, `o` → ো *or* nothing, any consonant
optionally followed by hasanta to form a conjunct).

Verified working on the real index: `dhaka`, `kolkata`, `sundorbon`, `muktijuddho`,
`rabindranath thakur`, `amar sonar bangla`, `padma setu`, `dhaka bisshobidyalay`.

Two policies keep it from doing harm:

- **All or nothing per query.** Transliterating only some tokens produced mixed Bangla+Latin
  AND-queries with *zero* results — worse than not correcting at all.
- **Only when the query is failing.** A fully-Latin query that already returns results is left
  alone, so `university of dhaka` stays English (and still finds ঢাকা বিশ্ববিদ্যালয়). If a
  Latin query returns nothing, it retries once with the transliteration, ratio guard dropped.

Known gaps: `kazi nazrul islam` and `bangladesher itihas` return Latin-matched results rather
than the better Bangla ones, because they already have hits and so are not retried. Inflected
forms (`bangladesher`) are not handled. Coverage is pinned by a 20-pair fixture test
(`banglish_fixture_coverage`) so it cannot regress silently — but tuning it properly needs the
evaluation harness, not more hand-picked words.

## HTTP endpoints

| Route | Returns |
|-------|---------|
| `GET /` | search page |
| `GET /search?q=` | HTML results with snippets, source links and per-stage timings |
| `GET /api/search?q=` | the same as JSON |
| `GET /suggest?q=` | autocomplete candidates from the term FST |
| `GET /cache/{doc_id}?q=&chunk=` | **cached snapshot**: the stored document, highlighted, anchored to the matching section, with licence and attribution |
| `GET /cache/{doc_id}?view=chunks` | the document split into its indexed chunks, each scored and labelled |
| `GET /cache/{doc_id}?view=terms&chunk=N` | **the exact terms the analyzer produced** — the fastest way to debug why something does or does not match |
| `GET /cache/{doc_id}?view=raw` | stored markdown as plain text |
| `GET /healthz` | liveness |

`?view=terms` and `?view=chunks` are the debugging tools. When a document does not
match a query it obviously should, look at the terms the indexer actually produced
rather than reasoning about the tokenizer.

## How it fits together

```
dump.xml.bz2
  → wikitext::to_markdown        strip templates/refs/tables, keep links
  → text::normalize              NFC-ish cleanup, joiners, quotes (case preserved)
  → chunker::chunk               heading-aware, 300–800 tokens, byte offsets
  → simhash + blake3             near-duplicate and exact-duplicate keys
  → store::pack                  append-only zstd packfiles, one frame per document
  → store::catalog               SQLite: document / chunk / link / source
  → index::builder               Tantivy, one document per chunk, plus terms+phonetic FSTs
  → index::search                parse → correct → retrieve → collapse → rerank → snippet
```

The index stores **no body text**. A result is `(chunk_id, score)`; titles, URLs,
snippets and the cached page are all read afterwards from the catalog and the
packfiles. One copy of the text, three consumers — which is what makes the cached
view nearly free. See [`wiki/03-data-model.md`](wiki/03-data-model.md).

## Layout

```
src/
  text/        pure functions: normalize, segment, stem, sentence-split,
               phonetic key, transliteration, weighted grapheme edit distance
  store/       packfile writer/reader, SQLite catalog, schema.sql
  index/       tantivy schema, builder, search pipeline
  ingest/      wikipedia XML streaming + the ingest pipeline
  api/         axum routes and server-rendered views
  wikitext.rs  wikitext -> markdown
  chunker.rs   heading-aware chunking
  highlight.rs snippets, marking, markdown rendering
  spell.rs     FST dictionaries, candidate generation, noisy-channel scoring
  query.rs     query parsing
```

Everything language-specific for Bangla is hand-written, because none of it exists
off the shelf: the light stemmer, the phonetic key, the Banglish transliterator, and
a Levenshtein variant that works over **grapheme clusters** rather than code points
(`ক্ষ` is three code points and one visual unit — code-point distance is simply
wrong for conjunct scripts).

## Tests

```bash
cargo test --release
```

132 tests, almost all pure-function level: normalization idempotence, token offsets that
slice back to their input, index/query analysis symmetry, golden Bangla stemmer
and sentence-splitting cases, wikitext edge cases (nested templates, self-closing
refs, degenerate heading lines), spelling precision and recall fixtures, packfile
round-trips, HTML-escaping of the cached view, percent-decoded display URLs,
streaming chunk reads matching per-document lookups, and link compaction
preserving every ranking signal.

## Not built yet

This is an MVP of the vertical slice, not the full plan. Deliberately missing:

- **the relevance evaluation harness** (nDCG over MIRACL-bn / BEIR qrels) — the most
  important next step, see [`wiki/06-relevance-and-eval.md`](wiki/06-relevance-and-eval.md)
- sharding and scatter-gather (one index, no shards yet)
- the bigram FST for context-aware correction, and query-log-driven autocomplete weights
- **incremental indexing** — `build` is all-or-nothing, so growing the corpus means
  rebuilding the whole index. This is the blocker for the full 7M-article English run
- the rest of English Wikipedia (314K of ~7M ingested) and the other corpora in
  [`wiki/12-data-sources.md`](wiki/12-data-sources.md)

MVP shortcuts taken against the plan, each cheap to undo: one crate with modules
instead of the 13-crate workspace; a handful of small numeric stored fields in the
index (not body text); SQLite lookups inside the rerank stage; zstd level 6 instead
of 19.
