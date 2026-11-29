# Decision Log

One row per choice: what was decided, what else was considered, why, and the measurement that
backs it. Entries without a measurement are marked `unmeasured` and are liabilities until a
pilot number replaces the reasoning. This file is also the spine of the eventual write-up.

Format: `D-nn · date · decision · alternatives · why · evidence`

---

## D-01 · 2026-11-29 · Rust + Tantivy as the engine core

**Alternatives:** write the inverted index from scratch; Lucene/Elasticsearch; Xapian; Meilisearch.

**Why:** Tantivy gives BM25, block-max WAND top-k, an FST term dictionary, columnar fast fields,
immutable segments and a pluggable `Directory` — the four pieces that make both "fast on a
laptop" and "scales to object storage" reachable. Writing postings from scratch would be a fine
education and a worse engine; the interesting work in this project is analysis, ranking,
spelling and storage layout, not re-deriving delta-encoded posting lists. Elasticsearch's JVM
does not fit in 8 GB alongside the index. Meilisearch optimises for instant-search UX, not for
corpus-scale control. Quickwit (also Tantivy-based) is the proven PB-scale shape, which makes
Tantivy the right substrate for the stated scaling ambition.

**Evidence:** `tantivy 0.27.0` confirmed current on crates.io, 2026-11-29. `unmeasured` beyond that.

## D-02 · 2026-11-29 · Corpus = downloaded open datasets, not personal files

**Alternatives:** index local notes/documents; run a crawler.

**Why:** User decision. Also the right one: datasets give licences, dump dates, link graphs and —
critically — public relevance judgments, none of which a personal folder provides.

**Constraint derived:** a dataset without a resolvable per-record source URL is unusable, because
the source link and the cache provenance banner both depend on it. See [12](12-data-sources.md).

## D-03 · 2026-11-29 · Rust API + server-rendered HTML (+htmx)

**Alternatives:** CLI only; separate Next.js frontend.

**Why:** User decision. Keeps the whole latency budget inside one process, no JS build step, and
the cache view / highlight / chunk-debug surfaces are server-side rendering problems anyway.

## D-04 · 2026-11-29 · Lexical ranking with a reranker trait; no embeddings in v1

**Alternatives:** hybrid BM25 + vector with RRF; learned sparse retrieval.

**Why:** User decision. 8 GB RAM cannot hold an ANN graph over tens of millions of chunks, and a
swapping vector index would destroy the latency story that is the point of the project. The
`Reranker` trait plus logged feature vectors means the hybrid/learned version is a later training
job rather than a redesign.

## D-05 · 2026-11-29 · Internal SSD, 90 GB hard cap

**Alternatives:** external SSD; fill the disk.

**Why:** User decision, and consistent with the measurement: 170 GB free, 8 GB RAM, 3.8 GB of
5 GB swap already in use. 90 GB leaves ~50 GB of merge/rebuild headroom plus ~30 GB for the OS.
An external SSD would also have skewed p99 benchmarks versus internal NVMe.

**Evidence:** `df -h` and `sysctl vm.swapusage`, 2026-11-29 — recorded in
[01](01-scope-and-constraints.md).

## D-06 · 2026-11-29 · One script-aware `mixed` analyzer, not per-language field pairs

**Alternatives:** the earlier research report's `title_bn`/`title_en`/`body_bn`/`body_en` schema.

**Why:** Per-language fields leave half of every document's fields empty, compute field norms
over half the corpus, split mixed-script documents (common in Bangla web text) across fields,
double the schema, and force the query planner to commit to a language before it can search. A
single field with ICU segmentation and per-token script-based stemming handles both languages
with none of that. A `minimal` analyzer is registered alongside for `title_exact` and `url_text`.

**Evidence:** `unmeasured` — Phase 2/6 should compare nDCG for both schemas on MIRACL-bn if time
allows. This is the most consequential reversal of the earlier report and deserves a number.

## D-07 · 2026-11-29 · Chunk/passage is the indexing unit

**Alternatives:** whole documents.

**Why:** BM25 length normalisation punishes long documents for their irrelevant parts; a query
matching two unrelated paragraphs scores as if it matched a passage. Chunking fixes both, makes
snippets and the cache view's deep links local, and is the unit any later reranker or embedding
stage wants. Cost is collapse-by-document at query time (~20 lines of collector logic).

**Evidence:** `unmeasured` — Phase 6 should report nDCG for chunk vs document indexing.

## D-08 · 2026-11-29 · No body text stored in the index; packfiles + byte offsets instead

**Alternatives:** Tantivy `STORED` fields and `SnippetGenerator`.

**Why:** The docstore would roughly double the index and make every result fetch decompress a
shared block. Storing bodies once in append-only zstd packfiles, with per-chunk byte ranges in
the catalog, gives a lean index, a better snippet scorer (ours, not the default), and the cached
snapshot view as a third consumer of the same bytes. The location tuple
`(pack_id, offset, len)` is already an object key plus an HTTP range.

**Evidence:** `unmeasured` — Phase 3's gate measures index vs pack vs catalog bytes.

## D-09 · 2026-11-29 · Packfiles, not one file per blob

**Alternatives:** content-addressed `blobs/ab/abcdef….zst`.

**Why:** Millions of small files cost inodes, 4 KB slack each, slow directory traversal and
painful backup on APFS — and become an unlistable, expensive bucket on object storage.

## D-10 · 2026-11-29 · SQLite catalog (WAL), Postgres-portable DDL

**Alternatives:** Postgres now; RocksDB/`redb`/`fjall` only; metadata inside Tantivy.

**Why:** Zero-ops, handles tens of millions of rows for point lookups and batch inserts, and
gives ad-hoc SQL for the eval and log tables — which is most of the relevance workflow. DDL is
written to port to Postgres with type substitutions only, and the hot
`chunk_id → location` lookup sits behind a `Catalog` trait so it can move to an embedded KV when
measurements demand it.

**Evidence:** `unmeasured` — Phase 4 should measure catalog lookup latency as a share of the
snippet budget.

## D-11 · 2026-11-29 · 8 shards, `doc_id % shard_count`, fixed at ingest

**Why:** Matches core count, keeps each merge small enough for 8 GB RAM, and forces the
scatter-gather code path (deadlines, partial results, `degraded` flag) to be real from day one
rather than a someday refactor. Fixed at ingest so rebuilds are stable and bisectable.

## D-12 · 2026-11-29 · Immutable generations with atomic `CURRENT` swap and retained rollback

**Why:** Safe concurrent reads with no locking, zero-downtime rebuilds, one-command rollback, and
the ability to bisect relevance changes by generation.

## D-13 · 2026-11-29 · Evaluation harness before ranking work; reuse public qrels

**Why:** The difference between an engine and a toy. Public judgment sets additionally provide
published BM25 baselines, which converts "feels good" into a comparable number.

## D-14 · 2026-11-29 · Data directory named `*.noindex`, Time Machine excluded

**Why:** Spotlight indexing a 60 GB Tantivy directory burns CPU and I/O and pollutes benchmarks;
Time Machine backing up reproducible derived data wastes the disk reserved for merges.

## D-15 · 2026-11-29 · Deploy on Windows / Ryzen 5; index on the SSD, never the HDD

**Alternatives:** serve from the HDD with aggressive warmup; serve from the Mac.

**Why:** the target box has 100 GB+ free SSD alongside its internal SATA HDD. An HDD seek is
~10 ms, so a query touching 20 random index locations would cost 200 ms before any work began,
and 8 GB of RAM cannot cache its way out of that. Putting the index, FSTs and catalog on the SSD
keeps the entire latency budget in [01](01-scope-and-constraints.md) intact and leaves the HDD
doing only what it is good at: sequential reads and writes for downloads, archives, retired
generations and the packfile backup. Full plan in
[13-deployment-windows.md](13-deployment-windows.md).

**Evidence:** user-reported hardware; `unmeasured` on the target until Phase 8.

## D-16 · 2026-11-29 · Pure-Rust word segmentation; ICU4C dropped (resolves O-1)

**Alternatives:** ICU4C via `tantivy-analysis-contrib`, as the earlier research report proposed.

**Why:** ICU4C is a C++ system library — keg-only on macOS, vcpkg on Windows — and the project
now has to build identically on both. Its decisive advantage is segmenting scriptio continua
languages (Thai, Chinese, Japanese), which are out of scope. Bengali is space-separated, so what
remains is punctuation, conjunct integrity and digit/Latin runs: a readable, testable rule table
over `unicode-segmentation`'s UAX#29 boundaries. The golden tokenization snapshots are the safety
net, and would surface any case that genuinely needs ICU's locale data with the input attached.

**Evidence:** `unmeasured` on token quality — Phase 2's golden set is the check. The portability
argument alone is decisive.

## D-17 · 2026-11-29 · No C++ dependencies; C dependencies only if vendored and `cc`-built

**Why:** this one rule is what keeps `cargo build` working on macOS/aarch64 and Windows/MSVC with
no system libraries and no second package manager. It rules out ICU4C and `rocksdb`, and it is
why SQLite (`rusqlite` with `bundled`) and `zstd` are acceptable while a `pkg-config` dependency
is not. The first exception granted is the first broken Windows build.

## D-18 · 2026-11-29 · Build-and-serve split used as a cross-platform seam

**Why:** the writer/reader separation was designed in [02](02-architecture.md) for scale, and it
pays off immediately: generations can be built on whichever machine has the fast disk and copied
to whichever machine serves. Packfiles being append-only and immutable makes the transfer
incremental rather than a full 40 GB copy each time.

**Must verify, not assume:** Tantivy index files are platform-independent in practice (both
targets little-endian, no native pointer sizes in the format), but this becomes a Phase 3 gate —
build 10k documents on the Mac, copy to Windows, assert identical result IDs and scores for the
smoke query set.

## D-19 · 2026-11-29 · Deterministic corpus tiers for the dev machine

**Alternatives:** different (smaller) datasets for Mac testing.

**Why:** `hash(doc_id) % 1000 < cutoff` makes a 10 GB tier a true random sample of the full
corpus, so bytes-per-document extrapolates honestly and an nDCG difference between tiers means a
corpus-size effect rather than an artefact of two unrelated samples. Every `eval_run` row records
its tier.

## D-20 · 2026-11-29 · Packfiles on the SSD first; HDD snippet-lane split as the growth path

**Why:** at the measured sizing, index + packs + catalog for ~75 GB of raw text fits inside the
PC's usable 75 GB SSD budget, and keeping one blob lane is simpler. If the pilot says the wanted
corpus does not fit, packs move to the HDD and a small SSD lane holding the first ~600 bytes of
each chunk serves snippets, while the cache view reads full bodies from the HDD — where a 15 ms
seek is invisible to a human who just clicked a link. The `BlobStore` trait and the
`(pack_id, offset, len)` location tuple are what make that a config change.

**Evidence:** `unmeasured` — depends on the Phase 3 bytes-per-document gate.

## D-21 · 2026-11-29 · No Docker on the Windows host; ship a single static binary

**Alternatives:** Docker Desktop with a Linux container (which would have made ICU4C trivial and
was the reason to reconsider D-16/D-17).

**Why:** on Windows a Linux container needs a WSL2 virtual machine, which claims roughly 3–4 GB
of an 8 GB host before the engine starts. Page cache is this design's only defence against
storage latency ([01](01-scope-and-constraints.md)), so that is a direct 2–3× hit to the cold p95
the whole plan is built around — compounded by VM-serviced page faults and double caching of the
same pages by guest and host, on a workload that is almost entirely mmap. Bind-mounted host
storage would also undo D-15 by putting a translation layer in front of the SSD.

And it would not buy the thing it appears to buy: a release Rust binary is already a single
statically linked file with no runtime, while the 40–60 GB of index and packfiles is copied with
`robocopy`/`rsync` either way. Docker mainly solves dynamic linking and runtime hell, which
static linking already solved.

**Consequence:** D-16 and D-17 stand. Reverse this immediately if the engine moves to a Linux
host, where containers cost nothing — but keep the pure-Rust segmenter regardless, since by then
it will be working and tested.

**Evidence:** `unmeasured` on this hardware. Cheap to settle if ever in doubt: run the same
benchmark natively and in a container on the target, and compare available memory, major fault
counts and p95. Worth doing once for the write-up.

## D-22 · 2026-11-29 · MVP built as one crate with modules, not the 13-crate workspace

**Why:** the module boundaries in [02](02-architecture.md) are all present (`text`, `store`,
`index`, `ingest`, `api`, plus `wikitext`, `chunker`, `highlight`, `spell`, `query`), but as
modules in one crate. Splitting into crates buys compile-time parallelism and enforced
boundaries; at this size it buys neither and costs churn. The split stays mechanical because
nothing crosses the boundaries that the plan said must not be crossed: `text` is pure functions
with no Tantivy or SQL, `MmapDirectory` is never named outside `index`, and no SQL exists outside
`store`.

**Reverse when:** compile times annoy, or a second binary needs a subset.

## D-23 · 2026-11-29 · zstd level 6, not 19

**Why:** measured. At level 19 compression was **49% of total ingest time** (8.2 s of 16.8 s per
2,000 documents). Level 6 cut that to 1.1 s — a 7× reduction in the dominant cost — for a small
ratio loss on prose. The plan guessed at level 19 with a trained dictionary; the measurement said
the guess was expensive and unnecessary at this corpus size.

**Evidence:** per-stage ingest timers, 2,000 Bangla Wikipedia articles, M2, 2026-11-29. Ingest
throughput went from 41 docs/s to ~190 docs/s across this and the related fixes.

## D-24 · 2026-11-29 · Per-page panic guard in ingest, with a visible counter

**Why:** two parser panics killed long ingest runs after thousands of documents (see the lessons
below). Bulk open data contains inputs no test fixture predicted, and losing a 15-minute job to
one malformed page is the wrong failure mode. The per-page `catch_unwind` skips that page, logs
its id and title, and increments a `skipped_broken` counter printed in the final summary — so the
bug is *visible* rather than silently swallowed.

**Why not just fix the parsers:** both were fixed, with regression tests. The guard is for the
third bug, which exists and has not been found yet.

## D-25 · 2026-11-29 · Measured: the link table, not the text, dominates catalog size

**The surprise.** After ingesting all of Bangla Wikipedia:

| Store | Size |
|-------|------|
| packfiles (every document body, zstd-6) | **368 MB** |
| SQLite catalog | **2.5 GB** |

The catalog is **7× the size of the text it describes**. [01](01-scope-and-constraints.md)
estimated "catalog ≈ 400 B/document + 120 B/chunk + 80 B/link". The 80 B/link was wrong by
roughly 2×, and links turned out to be the dominant row type.

**Why.** 3,348,212 link rows with a mean `dst_uri` length of **142 bytes**. The cause is
percent-encoding Bangla: one Bengali character is 3 UTF-8 bytes, which becomes **9 bytes**
percent-encoded (`%E0%A6%A2`), so `https://bn.wikipedia.org/wiki/ঢাকা` is stored as 66 bytes of
URL for 4 characters of title. Then `link_dst_uri` indexes all 3.3M of those strings again.

**Why it matters.** Not for this corpus — 2.5 GB sits comfortably inside the 90 GB budget. It
matters for [08](08-scaling-path.md): English Wikipedia is roughly 20× this corpus, which
projects to a ~50 GB catalog, and that *would* blow the budget on a store that holds no content.

**The fix (not yet applied — see O-16).** Three changes, in order of payoff:

1. Store the **unencoded title/path** in `link.dst_uri`, not the percent-encoded URL, and
   reconstruct the URL at render time from `source.url_template` — which is exactly what that
   column was specified for in [03](03-data-model.md) and which the MVP ignored. ~3× saving.
2. Drop `link_dst_uri` after the resolve pass; it is only needed during resolution.
3. If still too large, replace `dst_uri` with a 16-byte `blake3` hash for joining and keep
   human-readable URIs only on `document.canonical_uri`. The cost is losing the text of
   unresolved external links.

**Second measurement from the same run:** `resolve_links` took **13.6 minutes** of the 34-minute
ingest — three correlated-subquery `UPDATE`s over 192k documents and 3.3M links. It is a
one-time post-pass, but it is the single slowest step in the pipeline and wants rewriting as
joins over a temporary table before the corpus grows.

## D-26 · 2026-11-29 · Transliteration is an FST-guided beam search, not rule enumeration

**Alternatives:** enumerate all readings of a Banglish word from the rule table and filter by the
dictionary (the first implementation).

**Why it failed:** branching is multiplicative. `sundorbon` has nine ambiguous positions
(3 × 2⁸ = 768 readings), so any cap truncates — and truncating a *breadth-first* expansion drops
whole suffixes of the word. `bisshobidyalay` was unreachable at any practical cap.

**What works:** walk the word left to right keeping a frontier of partial Bengali strings, and
after each step discard any prefix that no indexed term starts with (`terms.fst` prefix walk).
The dictionary becomes the language model, so the rule table can stay deliberately loose and
ambiguous: `dh` → ঢ *or* ধ, `o` → ো *or* nothing (the inherent vowel), and any consonant
optionally followed by hasanta so conjuncts form. The FST removes the wrong branches for free.

Three further things the measurements forced:

1. **Explore every matching rule, longest first — not only the longest.** `muktijuddho` needs
   `d` + `dh` to build দ্ধ; the longest-match rule `ddh` → ধ preempted that path and the word
   was unreachable.
2. **Phala forms must be in the table.** বিশ্ব is typed `bissho`, where `ssh` encodes the
   conjunct শ্ব. Without `ssh → শ্ব` the beam builds বিশ্ and then mis-consumes the next letter.
3. **Prune per position, not globally.** Mid-word prefixes have no document frequency, so
   ranking the frontier by df is meaningless at that stage and lets far-advanced states crowd
   out early ones. Keep a budget per input position instead.

## D-27 · 2026-11-29 · Correction is all-or-nothing, and only fires on a failing query

**The bug it fixes:** per-token transliteration produced mixed Bangla+Latin AND-queries —
`dhaka bisshobidyalay` → `ঢাকা bisshobidyalay` → **zero results.** Worse than leaving the query
alone, because the user loses results they would otherwise have had.

**The policy:**

- A fully-Latin query transliterates **all** of its tokens or none of them.
- A query that already returns results is never hijacked, so `university of dhaka` stays
  English and still finds ঢাকা বিশ্ববিদ্যালয়.
- A query returning **zero** results is retried once with its transliteration, with the
  frequency-ratio guard dropped — there is nothing to protect when the answer is empty.
- The escape hatch (`nocorrect=1`, "search instead for") is always offered.

**Evidence:** zero-result rate over the 20-query benchmark set went to 0/20; `padma setu` went
from 0 hits to পদ্মা সেতু ranked first.

## D-28 · 2026-11-29 · Ranking bonuses are multiplicative, because BM25F is unbounded

**The bug.** Static rank and the early-chunk bonus were *added* to the score. But BM25F here
sums boosted per-field scores and lands in the hundreds, while `ln(1 + inlinks)` is single
digits — so document quality was roughly 4× too weak to ever change an ordering. The mechanism
was inert and looked like it worked.

**Observed:** `ভাষা আন্দোলন` ranked মৈতৈ ভাষা আন্দোলন (2 inbound links) and অসমীয়া ভাষা আন্দোলন
(5 links) above বাংলা ভাষা আন্দোলন (476 links) — the article every Bangla speaker means.

**The fix.** `score = bm25 × (1 + w_static·clamp(ln(1+inlinks)/9) + w_early·1/(1+ord))`, and the
exact-title promotion likewise multiplies. Scale-invariant, bounded, and it cannot overturn a
large relevance gap — all three properties are unit-tested rather than assumed. বাংলা ভাষা
আন্দোলন now ranks first.

**Unvalidated:** the weights (0.22, 0.06, 0.45) are guesses. The *shape* is a correctness fix;
the *values* need [06](06-relevance-and-eval.md). Do not tune them by looking at queries.

---

## Lessons from building the MVP (raw material for the write-up)

Three bugs worth remembering, because each is a category rather than a one-off:

1. **Case folding and digit folding must be token filters, not character filters.** The first
   implementation normalized text at ingest *including* lowercasing and folding ০–৯ to 0–9, then
   stored that. It would have displayed every cached Bangla page with ASCII digits and every
   Latin title lowercased. Normalization splits in two: character-level cleanup (joiners, quotes,
   whitespace) is applied once and stored; case and digit folding happen per token inside the
   analyzer, where they do not touch what the user sees. This is what real analyzers do, and the
   reason is display, not correctness.

2. **Two separate char-boundary panics in the wikitext parser**, both from assuming one byte per
   character: `inner[sp + 1..]` after finding a whitespace character that turned out to be
   U+00A0, and `trimmed[level..len - closing]` on a line that was nothing but `=` signs. Rust
   turns these into panics rather than silent corruption, which is the good outcome — but they
   only appeared 4,000 and 8,000 documents into a real dump. **Fuzzing the markup parsers, as
   [09](09-ops-and-quality.md) says, was not optional advice.**

3. **A self-closing `<ref />` made the stripper search forward for the next `</ref>`** and delete
   everything in between — silent data loss, no panic, and invisible without looking at the
   stored text. Found by writing a test with a *realistic* mix of ref forms rather than the one
   form I had in mind. The `?view=raw` cache route is what made it visible.

4. **An inert mechanism looks exactly like a working one.** Static rank was implemented,
   populated, wired into the scorer — and three orders of magnitude too small to matter. Nothing
   errored. The only way it surfaced was a query whose right answer I happened to know
   (D-28), which is precisely the fragile detection method the eval harness exists to replace.

5. **Pruning by the wrong signal, twice.** Candidate corrections were truncated after sorting
   *lexicographically*, so ASCII-leading junk survived and the correct Bengali words were
   discarded — that is how `ঢকা` became `ডাকা` and `রবিন্দ্রনাথ` became `0রবীন্দ্রনাথ`. Then the
   transliteration beam was pruned by document frequency at a point where every candidate was a
   partial prefix with no frequency at all. Both bugs were invisible on small fixtures and
   obvious on 192k documents.

6. **Fixing relevance one query at a time is the trap the plan warned about.** Several of these
   fixes were found by picking a query, disliking the answer, and chasing it. That found real
   bugs, but it is not a method — the stopping condition is "queries I thought of look good",
   which is unfalsifiable. The transliteration work is now pinned by a 20-pair fixture test; the
   ranking weights are explicitly marked unvalidated. **Phase 6 is the next thing to build.**

The ordering lesson: #2 and #3 were both found by looking at stored output on real data, not by
reasoning about the code. The `?view=raw` / `?view=terms` debug routes from
[07](07-cache-view.md) paid for themselves within an hour of existing.

---

## Open — decide with a measurement

| # | Question | Decide in | How |
|---|----------|-----------|-----|
| ~~O-1~~ | ~~ICU4C vs pure-Rust segmentation~~ | **resolved** | decided by D-16: pure Rust, for Windows portability |
| O-2 | zstd level and whether per-language trained dictionaries pay off | Phase 3 | compression ratio and decompress latency on a 10k-document sample per language |
| O-3 | Final corpus size and dataset mix | Phase 3 gate | bytes/doc measurement × 90 GB cap |
| O-4 | Chunk target size (300 / 500 / 800 tokens) and overlap | Phase 6 | nDCG@10 on MIRACL-bn for each setting |
| O-5 | Bangla light-stemmer aggressiveness (which suffix families to strip) | Phase 6 | nDCG per rule set; keep only rules that help |
| O-6 | Field boost values | Phase 6 | coordinate sweep against nDCG, recorded per `eval_run` |
| O-7 | Auto-correct thresholds `τ_high` / `τ_low` | Phase 7 | typo fixture recall vs must-not-correct precision |
| O-8 | Whether positions on `anchor_in` are worth their bytes | Phase 8 | index size delta vs nDCG delta |
| O-9 | Merge policy and target segment size | Phase 8 | p95 latency and merge wall-time at full corpus size |
| O-10 | `title_exact` and `url_text` — do they earn their index space | Phase 6 | ablation on nDCG |
| O-11 | Whether the earlier report's "B-CORE" Bangla corpus exists as described | Phase 3 | verify on HuggingFace before planning around 52 GB of Bangla |
| O-12 | Tantivy index portability macOS/aarch64 → Windows/x86_64 | Phase 3 | build 10k docs on the Mac, copy, assert identical smoke-query results and scores |
| O-13 | Packs on SSD vs packs on HDD + SSD snippet lane | Phase 3 gate | bytes/doc measurement against the PC's 75 GB usable SSD |
| O-14 | Shard count for serving on the PC | Phase 8 | 8 shards suits 8 cores, but measure 4 vs 8 vs 16 for p95 at full size on the target |
| O-15 | Whether 8 GB is enough on Windows or the 16 GB upgrade is required | Phase 8 | p95 cold/warm and available-memory headroom at full corpus size |
| O-16 | Link-table URI storage (see D-25) | before ingesting English Wikipedia | apply fixes 1–2, re-measure catalog bytes per document and per link |
| O-17 | `resolve_links` rewrite from correlated subqueries to joins | before the corpus grows | wall-clock of the resolve pass at 192k vs 400k documents |
