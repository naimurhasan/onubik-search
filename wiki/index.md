# Onubik Search — Project Wiki

A Bangla + English full-text search engine in Rust. Developed on an 8 GB M2 Mac, deployed on an
8 GB Ryzen 5 Windows box with an SSD + SATA HDD, and architected so the same code shape scales
to terabytes and petabytes without a redesign.

Read in this order.

| # | Doc | What it answers |
|---|-----|-----------------|
| 00 | [Glossary](00-glossary.md) | Plain-language meaning of corpus, reranker, BM25, posting list, FST, nDCG… |
| 01 | [Scope & constraints](01-scope-and-constraints.md) | Goals, non-goals, real hardware budget, capacity math |
| 02 | [Architecture](02-architecture.md) | Layers, dataflow, crate layout, index generations |
| 03 | [Data model](03-data-model.md) | Blob packfiles, SQLite catalog DDL, source-link schema, Tantivy schema |
| 04 | [Text pipeline](04-text-pipeline.md) | Bangla/English normalization, tokenization, stemming, sentence splitting |
| 05 | [Spelling & suggest](05-spell-and-suggest.md) | "Did you mean" for both languages, Banglish typing, autocomplete |
| 06 | [Relevance & evaluation](06-relevance-and-eval.md) | Ranking stages, reranker hook, gold judgments, nDCG harness |
| 07 | [Cache view](07-cache-view.md) | Google-style cached snapshot, chunk anchors, highlighting, safety |
| 08 | [Scaling path](08-scaling-path.md) | GB → TB → PB, sharding, object storage, latency budget |
| 09 | [Ops & quality](09-ops-and-quality.md) | Observability, testing, security, macOS gotchas |
| 10 | [Roadmap](10-roadmap.md) | Phases with measurable exit gates |
| 11 | [Good-practices checklist](11-good-practices-checklist.md) | The things usually missed; tick these off |
| 12 | [Data sources](12-data-sources.md) | Which open datasets to download, and why source URLs decide it |
| 13 | [Windows deployment](13-deployment-windows.md) | Shipping to the Ryzen 5 / SSD + HDD box, portability rules, setup sheet |
| 14 | [Stack](14-stack.md) | Every tool and crate chosen, with versions, and what was rejected |
| 15 | [English corpus manifest](15-english-corpus-manifest.md) | Verified download pages, sizes and document counts per category |
| — | [Decisions log](decisions.md) | Every choice, the alternatives, and the measurement behind it |
| — | [Blog notes](blog-notes.md) | Raw material for the write-up (later, not now) |

## The one-paragraph version

Download open, permissively licensed document collections that carry a real source URL.
Normalize each document to markdown, store its bytes once in append-only compressed
packfiles, and record everything else in a SQLite catalog — including a link table, which
gives both clickable source links and inbound anchor text for ranking. Split documents into
heading-aware chunks and index the chunks in Tantivy, storing no body text in the index
itself: results carry byte offsets back into the packfile, so snippets, highlighting and the
cached-page view all read the same single copy of the text. Query time is a pipeline —
normalize, detect script, spell-correct, retrieve top-1000 cheaply, rerank top-100 with a
pluggable scorer, then build snippets. Correctness is defended by a nDCG harness over human
relevance judgments, not by intuition.

## Status

Planning only. No code written yet. Decisions taken so far are recorded in
[decisions.md](decisions.md); open questions are at the bottom of that file.

Two machines: develop and test on the Mac at 10/20/30/50 GB tiers, serve the full corpus from
the Windows box. See [13](13-deployment-windows.md) for what that changes (chiefly: no ICU, a
two-target CI matrix, and index files that must be proven portable).
