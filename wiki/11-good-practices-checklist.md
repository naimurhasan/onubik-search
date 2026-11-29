# 11 — Good Practices You Didn't Ask About

Answer to "suggest if I'm missing any good practice". Grouped by how much they'd hurt to skip.
The ones marked ★ are the ones most small search projects get wrong.

## Would sink the project

- ★ **Build the evaluation harness before tuning relevance.** Without nDCG over real judgments,
  relevance work is superstition. See [06](06-relevance-and-eval.md).
- ★ **Reuse public judgments instead of writing your own.** MIRACL-bn, Mr. TyDi-bn, BEIR and
  MS MARCO give you graded judgments *and* published BM25 baselines to compare against. This
  turns "it feels good" into "0.41 nDCG@10 vs 0.39 baseline".
- ★ **Index/query symmetry as an executable property test.** The number one cause of
  "it can't find a document I know exists".
- ★ **Grapheme-cluster-aware edit distance for Bangla.** Code-point Levenshtein is simply wrong
  for conjunct scripts and silently ruins spelling correction.
- **Resumable, checkpointed, idempotent ingest.** You will Ctrl-C a 6-hour job. Commit the
  cursor in the same transaction as the batch.
- **Disk headroom pre-flight before every merge/build.** A merge that fills the disk is the one
  failure mode that can cost you the whole index.
- **Reject datasets without a resolvable source URL.** Half your feature set depends on it.
  See [12](12-data-sources.md).

## Would cost you weeks of rework

- ★ **Keep body text out of the index.** Store it once in your own packfiles with byte offsets.
  Smaller index, better snippets, and the cache view falls out for free.
- ★ **Touch `MmapDirectory` in exactly one module.** Tantivy's `Directory` trait is the seam to
  object storage. One leaked assumption turns a port into a rewrite.
- ★ **Immutable index generations with an atomic manifest swap**, and keep the previous
  generation for one-command rollback.
- **Packfiles, not one file per blob.** Millions of small files punish every filesystem and every
  object store. `(pack_id, offset, len)` is already an S3 range request.
- **Scatter-gather across shards from day one**, even with 8 shards on one machine, including
  per-shard deadlines and a `degraded` flag in the API response. Retrofitting partial-failure
  semantics into a response type is miserable.
- **Separate writer and reader processes** from the start.
- **Deterministic subset sampling** (`hash(id) % 100 < N`) so the pilot measurement honestly
  extrapolates to the full run.
- **Reproducible builds** — same inputs and code produce the same index statistics — or you
  cannot bisect a relevance regression.

## Would quietly degrade quality

- ★ **Index inbound anchor text.** The words other pages use to link to a page are often better
  than its own title. Cheapest large relevance win available, and only possible if you store the
  link edges.
- ★ **Near-duplicate detection (SimHash) and collapsing.** Open corpora are full of near-copies;
  a top 10 containing five versions of one page reads as broken.
- ★ **Phrase and proximity scoring.** Term co-occurrence in a window is a much stronger signal
  than bag-of-words BM25 alone. This is why positions are worth their index size.
- **Chunk/passage-level indexing with collapse**, so long documents are not penalised and
  snippets are local.
- **Query-biased snippets with sentence-boundary awareness** — and Bangla sentences end with `।`,
  which no default segmenter knows.
- **Keep stopwords.** IDF already handles them, and removing them breaks phrase queries.
- **An un-stemmed `title_exact` field** for exact-match boosting on navigational queries.
- **Per-chunk language detection**, not per document. Mixed-script documents are the norm in
  Bangla web text.
- **Site/source diversity in the top 10.**
- **Recency decay as a feature, not baked into the index.**
- **Transliteration (Banglish → Bangla) query expansion.** Probably the highest-value *user-facing*
  feature here: most Bangla users do not have a Bangla keyboard. Few small engines do it.
- **Never auto-correct a token that exists in the corpus with decent frequency**, and always offer
  "search instead for". A wrong auto-correction costs more trust than a missing suggestion.
- **Legacy Bangla encoding detection** (Bijoy/ASCII-mapped fonts). Silently indexing mojibake
  poisons your term dictionary and your IDF.
- **Fold Bengali digits ০–৯ to ASCII** at index and query time.

## Would make life harder than necessary

- ★ **`?explain=1` and a `view=terms` debug surface, built early.** Relevance debugging without
  seeing the actual indexed terms and the score breakdown is guesswork. Also the best screenshots
  you will have for the write-up.
- **Per-stage latency histograms, p50/p95/p99, warm vs cold stated explicitly.** An average over
  an mmap index larger than RAM is a meaningless number.
- **Slow-query log with full span trees.**
- **`onubik doctor`** — one command that validates the whole installation.
- **Query cache keyed by `(query, filters, generation)`** so a new generation invalidates for
  free.
- **Caps on fuzzy/prefix expansion, clause count, phrase slop and query length.** An unbounded
  wildcard is a self-inflicted DoS.
- **Top-k only. Never count all matches** on the hot path — it disables block-max WAND skipping
  and is often 100× slower than the search itself.
- **A decision log with the measurement attached** ([decisions.md](decisions.md)). Also the raw
  material for the blog.

## Cross-platform, easy to miss

- ★ **No C++ dependencies; C only if vendored and `cc`-built.** One rule, and `cargo build` works
  on macOS/aarch64 and Windows/MSVC with no second package manager.
- ★ **Run the test suite on the deployment target in CI**, not only on the dev machine. A
  cross-platform Rust project tested on one platform is cross-platform in aspiration.
- ★ **`.gitattributes` with `* text=auto eol=lf` before the first fixture exists.** CRLF checkout
  silently breaks every golden snapshot and byte-offset test, confusingly.
- **`CURRENT` as a file, never a symlink or junction.** `fs::rename` replaces a file atomically on
  Windows but fails on an existing directory.
- **On Windows a mmapped file cannot be deleted**, so disk headroom must assume a retired
  generation is still on disk until its searchers close.
- **Exclude the data and `target` directories from Defender** (Windows) and name them `*.noindex`
  (macOS). Antivirus scanning every index write is the largest single build-throughput loss on
  Windows.
- **Never compare benchmarks across machines.** Different ISA, different SIMD paths, different
  storage. Record the machine in every result row.
- **Prove index files are portable** between build host and serve host rather than assuming it.

## macOS-specific, easy to miss

- ★ **`.noindex` suffix on the data directory** so Spotlight does not index your search index.
- **`tmutil addexclusion`** so Time Machine does not back up 60 GB of derived data.
- **Record power state and thermal conditions with every benchmark.** A throttled M2 produces
  numbers you cannot compare.
- **Raise `ulimit -n`** before serving many shards over mmap.
- **No system libraries at all** — no ICU4C, no `pkg-config`. The first one you add is the first
  thing that breaks the Windows build.

## Legal and ethical, non-optional if published

- **Record licence + attribution per source and render it in the cache view.** Serving a stored
  copy is redistribution.
- **Honour `noarchive` and per-source cache opt-outs.**
- **Sanitize cached HTML, strict CSP, separate origin for any raw-HTML rendering, decompression
  size caps.** This is the one genuinely dangerous surface in the project.
- **`X-Robots-Tag: noindex` on your own cache routes**, so you do not become someone else's
  mirror.
- **A `SOURCES.md`** listing every dataset, licence, dump date and URL.

## Deliberately *not* recommended (yet)

- Embeddings/hybrid retrieval on this hardware at corpus scale. Right call later, wrong call now;
  the `Reranker` trait is where it attaches.
- A learned reranker before you have judgments and click logs.
- A web crawler in v1 — robots, frontier, politeness, re-crawl and near-dupe handling are a
  project of their own.
- Elasticsearch/OpenSearch as a fallback. Fine engines, wrong project: the point is to build the
  thing, and the JVM would not fit in 8 GB alongside everything else anyway.
