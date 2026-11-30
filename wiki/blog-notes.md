# Blog Notes (for later)

Not the post. Raw material, collected as you build, so the write-up is a matter of selection
rather than recall. **Add to this file in the same commit as the work it describes** — the
numbers and the frustrations are both unrecoverable a month later.

## Working title candidates

- *A Bangla search engine on an 8 GB laptop — and why the architecture would survive a petabyte*
- *What a search engine actually is: 90 GB, one MacBook, two scripts*
- *Did you mean: আমার সোনার বাংলা — spelling correction for a script edit distance gets wrong*

## The narrative spine

The post works if it answers one question per section, and each answer carries a number:

1. **Why build one at all** — what you learn that using Elasticsearch never teaches you.
2. **Why Rust and Tantivy** — and what you'd have had to write yourself (D-01). The honest
   version: Tantivy is the boring part done right so you can spend your time on analysis,
   ranking and storage layout.
3. **The constraint is RAM, not disk** — 8 GB, 3.8 GB of swap already gone, an index larger than
   page cache. Every design decision downstream falls out of this. This is the most interesting
   frame in the whole post, because it inverts the usual "just add RAM" advice.
4. **Bangla is where the engineering is** — the section nobody else has written:
   - code-point edit distance is *wrong* for conjunct scripts; `ক্ষ` is three code points and one
     visual unit, so a one-finger typo looks like distance 3
   - `unicode-segmentation` doesn't know `।` ends a sentence, which quietly destroys chunking and
     snippets
   - no Snowball stemmer exists, so you write a light suffix stripper and tune it against nDCG
   - the real confusion table (শ/ষ/স, ন/ণ, জ/য, ই/ঈ) is phonetic, not typographic — so Bangla
     needs a phonetic key, not a keyboard-adjacency model
   - most Bangla users don't have a Bangla keyboard, so transliteration is not a nice-to-have
   - legacy Bijoy-encoded text still shows up in corpora and renders as Latin garbage
   - good, licence-clean, URL-bearing Bangla text is genuinely scarce — a data problem, not a
     code problem
5. **Keeping text out of the index** — one copy in zstd packfiles, byte offsets in the catalog,
   three consumers (snippets, cache view, re-chunking). Show the before/after index size.
6. **Bringing back the cached view** — the feature Google retired, nearly free once storage is
   laid out this way, and far more useful as a *debugging* tool (`?view=terms`) than as
   nostalgia. Screenshot the Bangla cache page with highlights.
7. **Measuring relevance instead of asserting it** — nDCG against MIRACL-bn's human judgments,
   compared to the *published* BM25 baseline. Show the `eval_run` table: which changes helped and
   by how much. The ranked payoff list from [06](06-relevance-and-eval.md) is the takeaway table.
8. **Why it would scale** — immutable generations, shard scatter-gather with deadlines, one
   `Directory` seam, `(pack_id, offset, len)` as an S3 range request. The claim is credible only
   because of the object-storage spike in Phase 9 — one measured query served from object storage
   beats any amount of architecture diagramming.
9. **What I'd do differently** — write it honestly; it is the section readers trust.

## Measured, 2026-11-29 — first full run (Bangla Wikipedia, M2, 8 GB)

| Metric | Value |
|--------|-------|
| documents / chunks | 192,337 / 1,239,011 (6.4 chunks per document) |
| links extracted / resolved | 3,348,212 / 1,836,707 |
| dictionary terms (df ≥ 2) | 630,490 |
| ingest wall clock | 34 min (~190 docs/s), of which **13.6 min was `resolve_links`** |
| index build | ~4 min |
| index size | 358 MB → **1,862 B/document, 289 B/chunk** |
| packfiles (zstd-6) | 368 MB → 1,915 B/document |
| catalog | 2.5 GB (**7× the text it describes** — see D-25) |
| query p50 / p95 warm | **9.0 ms / 13.0 ms** |
| query p50 / p95 cold | 29 ms / 66 ms |
| stage split (warm) | retrieve 2.7 ms, rerank 1.5 ms, snippet 6.3 ms |
| banglish beam query | ~21 ms total (correct stage 4.2 ms) |
| zero-result rate (20 queries) | 0/20 |
| tests | 105 |

Two numbers worth leading with in the post: **1.8 KB of index per document**, and **p95 of
13 ms over 1.24 million chunks on a laptop whose swap was already three-quarters full.** The
second is the whole "RAM is the constraint" thesis paying off — the index is 358 MB, so it
*fits* in page cache, which is exactly what keeping body text out of the index bought.

The ingest counter-number: zstd level 19 was 49% of ingest time. Level 6 made ingest 4.6×
faster. I had written level 19 into my own plan.

## Numbers to capture as you go

Keep these in a table in this file, with date, git SHA and machine state:

- bytes per document and per chunk, per language; index vs pack vs catalog vs FST split
- `space_usage()` per field — which field actually ate the disk
- index build throughput (docs/s, MB/s), peak RSS, swap delta during build
- zstd ratio per language, with and without a trained dictionary
- p50/p95/p99 per pipeline stage, warm and cold, at pilot size and at full size
- latency vs shard count; latency vs result count; cost of `count` vs top-k
- nDCG@10, MRR, Recall@100 per `eval_run`, with the one-line description of the change
- the published baseline you're comparing against, cited
- spelling: top-1 correction rate, false-correction rate, suggest p99
- what the zero-result rate was before and after transliteration support

## Screenshots to take (while it's fresh)

- Bangla query with "Showing results for … / Search instead for …"
- Banglish query (`amar sonar bangla`) returning Bangla results
- a cached page, highlighted, scrolled to the matching chunk, with the attribution banner
- `?view=chunks` — the document decomposed into indexed chunks with scores
- `?view=terms` — the actual term list, showing the stemmer's output
- `?explain=1` — BM25 tree plus rerank feature contributions
- the `eval_run` history table
- a flame graph or per-stage latency histogram

## Moments worth writing down when they happen

A one-line note the day it happens is worth a paragraph of reconstruction later:

- the first query that returned nothing when it obviously should have (and what it actually was)
- the first time the disk nearly filled during a merge
- the first relevance "improvement" that the eval harness proved was a regression
- whatever the Bangla stemmer broke that you didn't predict
- the moment the index exceeded RAM and what the latency graph did
- the first thing Spotlight did to your benchmark

## Tone notes

Numbers over adjectives. "Blazing fast" means nothing; "p95 of 23 ms over 14 M chunks on a 2022
MacBook Pro" means something. Every architectural claim about scaling should be followed by the
seam that makes it true, or dropped. Where you don't know, say so — the open questions in
[decisions.md](decisions.md) are more interesting to readers than confident guesses.

## Measured, 2026-11-30 — Bangla Wikipedia on a 7200 RPM HDD

Machine: AMD Ryzen 5 3400G (4C/8T), 13.9 GB RAM, Toshiba HDWD110 1 TB HDD, Windows 11,
x86_64-pc-windows-msvc. Everything — index, packfiles, catalog, dump — on the HDD.
Defender exclusions NOT applied, so these are pessimistic.

### The headline

> **RETRACTED — these numbers were never cold.** RAMMap's `-Ew` flag empties *working
> sets*, not the standby list, so the file cache stayed fully populated and every
> "cold" reading below was a warm one. Verified on 30 November: `-Ew` moved the
> standby list from 7,173 MB to 7,300 MB (i.e. not at all), while **`-Et`** dropped it
> from 6,866 MB to 10 MB. The real first-touch median is **230 ms**, not 17.3 ms —
> see "Cache behaviour, measured properly" below. Keeping the retraction visible
> because the mistake is more instructive than the number: a cache-emptying step that
> silently does nothing makes a cold benchmark indistinguishable from a warm one, and
> nothing in the output says so.

| | "cold" (actually warm) | warm |
|---|---|---|
| p50 | 17.3 ms | 14.2 ms |
| p95 | — | 17.5 ms |
| max | 21.5 ms | — |

### Ingest: the algorithm mattered more than the hardware

| | Mac, SSD, old code | Windows, HDD, new code |
|---|---|---|
| ingest | 34 min | **11.2 min** |
| resolve_links | 13.6 min | **62 s** |
| catalog | 2,608 MB | **1,044 MB** |
| index | 358 MB | 328 MB |

Ingest on the *slow* disk is 3× faster than it was on the *fast* one. The fix was not
hardware.

### The bug that made the HDD look hopeless

First HDD run decayed 76 → 7 docs/s as the catalog grew. `link` was `WITHOUT ROWID`
keyed on `(src_doc_id, dst_key)` where `src_doc_id` is a blake3 hash — so every row was
three random B-tree writes, and once the trees outgrew cache each one was a seek. The
decay *shape* was the clue: a flat-but-slow line is a slow disk, a decaying line is a
cache falling out from under a random-access pattern.

Making `link` append-only with indexes built after the load took it to a flat ~330 docs/s.

### The bug that cost more time than the real one

The ingest appeared to hang: zero CPU, zero I/O, `Wait / Executive`, on an idle machine.
Not the disk and not the code — a scheduled task running `cmd /c "... > log 2>&1"` blocks
forever once the 8 KB stdout buffer fills. The process was wedged writing its own log.

Diagnostic worth keeping: *slow* and *blocked* look alike from outside, but blocked shows
no CPU **and** no I/O. Check both before tuning anything.

### Still unmeasured

All of the above is 192k documents and a 328 MB index — which fits in 13.9 GB of RAM with
room to spare. The interesting case is a corpus larger than RAM, where cold is the normal
state rather than the exception. That is what the English run is for.

## Ingest on a spinning disk: five fixes, 2026-11-30

Same machine, same disk, same corpus throughout. Every fix below was invisible on the
Mac: a 525 MB dump fits in page cache and an SSD makes random access nearly free.

| state | Bangla | English |
|---|---|---|
| original | 76 → 7 docs/s, decaying | 22 docs/s |
| append-only link table, bulk pragmas | 330 docs/s, flat | — |
| + buffer the compressed read side | — | 31 docs/s |
| + prepare documents across 8 cores | — | 204 docs/s (empty catalog only) |
| + in-memory dedup, deferred indexes | **652 docs/s** | **~200 docs/s sustained** |

Full Bangla: 192,342 documents in **285 s**, down from 674 s, 1,853,230 links resolved
(identical count, so the speedups changed no data).

### The one measurement to keep

500 English articles, identical binary, identical dump, identical disk:

| target catalog | wall time |
|---|---|
| empty | **3.1 s** |
| 1.9 GB | **253.9 s** |

**82× slower** for the same work. The only variable is whether the database still fits
in the SQLite page cache. Below the line a B-tree probe is a memory access; above it,
a 10 ms seek. That single threshold explains every ingest problem of the day.

Pair this with the query-side result — first touch 230 ms vs 14 ms once cached, a 16×
gap — and the lesson is that the same cheap hardware looks fine or hopeless depending
entirely on whether the bytes are already in RAM. Reads were *not* almost free; I only
believed that because my cache-emptying step did nothing.

### Diagnostics worth reusing

- *Slow* and *blocked* look identical from outside. Blocked shows no CPU **and** no I/O.
- A flat-but-slow rate is a slow device; a **decaying** rate is a cache falling out from
  under a random-access pattern.
- Low CPU *and* low disk utilisation together mean neither is the limit: it is latency,
  which means seeks, which means the access pattern is wrong.

### Peeling the onion, 2026-11-30 — fixes six and seven

Every fix exposed the next, because each one removed enough random I/O to make the
remaining source measurable. Fix five left the ingest at 148 docs/s decaying to 43.
Two more layers were hiding under it.

**Six: `PRAGMA foreign_keys = OFF` during bulk load.** Both child tables declared
`REFERENCES document(doc_id)`, and `document`'s primary key is a 32-byte BLOB. With
enforcement on, SQLite probes the parent key for every child row — about 6 chunks and
20 links per document, so roughly 26 random reads into a 4 GB index, per document.

**Seven: defer the primary-key index itself.** After fix six the disk counters read
72 four-kilobyte reads per second at 13.3 ms each: 96% of a 7200 RPM disk's available
time, with the process at 4-24% CPU and one thread parked in `PageIn`. Three and a bit
random reads per document, with dedup in memory and every secondary index deferred,
left one suspect:

```sql
doc_id BLOB PRIMARY KEY
```

In SQLite a non-INTEGER `PRIMARY KEY` is not the table's storage order — it is an
automatic unique index kept on the side. Each row appended sequentially, then shoved a
random 32-byte key into a B-tree larger than the page cache. Making `doc_id` a plain
column and creating `document_pk` with the other deferred indexes took Bangla from
652 to 879 docs/s.

The lesson for the write-up: `PRIMARY KEY` on a non-integer column is an index, and an
index you maintain during a bulk load is a random write per row. The declaration reads
like a constraint; it costs like a data structure.

### What the laptop could never have told me

Not one of the seven fixes was visible on the Mac. An SSD makes random access nearly
free, and the 525 MB Bangla dump never leaves page cache. The spinning disk did not
merely slow the program down — it made a whole class of design error *legible*. Cheap,
slow hardware is a better teacher than fast hardware, because it refuses to hide your
access patterns.


### Cache behaviour, measured properly — 30 November 2026

Measured against the live bilingual index: 506,501 documents, 5,276,798 chunks,
1,533,894 dictionary terms, 1,668 MB of Tantivy index beside a 4,613 MB catalog and
1,608 MB of packfiles — 7.9 GB of stores against 13.9 GB of RAM.

The instrument that made this worth doing was per-query **logical versus physical**
read accounting: `GetProcessIoCounters` for what the process asked for, PDH
`\PhysicalDisk(0 D:)` raw counters for what actually reached the platter. The gap
between them is the cache hit rate, measured rather than inferred.

| | first ask | re-ask |
|---|---|---|
| median latency | **230 ms** | **14 ms** |
| p90 | 631 ms | — |
| logical reads | ~190 | ~190 |
| physical reads | many | **0** |

**The work does not change. Only where the bytes live changes.** The logical read
count is the same to within noise; the first ask pays ~10 ms of seek for each page
the second ask finds in RAM.

The device, measured on its own with diskspd:

| pattern | throughput |
|---|---|
| random 4 KB, one outstanding | 0.65 MiB/s (165 IOPS) |
| random 4 KB, 16 outstanding | 1.39 MiB/s (355 IOPS) |
| sequential 1 MB | 182.83 MiB/s |

**281× between random and sequential on the same platter.** Every performance problem
in this project reduces to which side of that ratio the access pattern lands on.

### Two experiment-design mistakes worth not repeating

1. **A cache-emptying step that silently fails looks exactly like a fast disk.** Always
   assert the effect — read the standby-list counter before and after and fail loudly
   if it did not drop. The fixed harness records both values per query so the report
   can prove the cache was cold.
2. **Running the warm sweep first poisons every later experiment.** Sweeping 1,722
   queries pulled the whole working set into a 7.4 GB standby cache, so the
   "cold" runs that followed — using *the same queries* — measured a warm machine and
   produced a 1.0× penalty. Cold experiments need a query set disjoint from every
   earlier pass, and should run first.
