# 06 — Relevance & Evaluation

## Build the ruler before the thing you measure

The order here is not negotiable: **the evaluation harness comes before any ranking tuning.**
Without it, "improving relevance" means changing a boost, searching three queries you remember,
and declaring victory. With it, every change produces a number and a regression gate.

This is the most commonly skipped practice in small search projects and the one that most
separates a toy from an engine.

### Free ground truth

You do not need to write judgments by hand. Open IR datasets ship human relevance judgments
(`qrels`) and published BM25 baselines, in both your languages:

| Set | Language | What it gives |
|-----|----------|---------------|
| **MIRACL** (bn) | Bangla | Wikipedia-based corpus + queries + human graded judgments, plus published BM25 and dense baselines |
| **Mr. TyDi** (bn) | Bangla | same shape, well-known BM25 baseline numbers |
| **TyDi QA** (bn) | Bangla | question/answer passages, useful for a QA-flavoured eval |
| **BEIR** suite | English | 15+ task sets (nfcorpus, scifact, trec-covid, quora…) with qrels |
| **MS MARCO** dev | English | 6,980 queries with judgments; the industry reference |

The move: index the MIRACL-bn and a couple of BEIR corpora *as part of your corpus*, then score
your engine on their queries and **compare your nDCG@10 to the published BM25 baseline.** That
single comparison tells you whether your tokenizer, stemmer and field weights are actually good
— and it is a far stronger blog claim than any screenshot.

Expect your first Bangla number to be *below* the published baseline. The gap is almost always
the tokenizer, and chasing it is where the real learning (and the real blog content) is.

### Metrics to compute

- **nDCG@10** — headline quality number.
- **MRR@10** — "did the first result answer it".
- **Recall@100 / Recall@1000** — judges stage 1 only. If recall@1000 is low, no reranker can save
  you; the bug is in retrieval or analysis, not scoring.
- **Latency p50/p95/p99**, warm and cold, per stage.
- **Zero-result rate** and **correction rate** over the query log.

Implement these as pure functions in `onubik-eval` (they are a dozen lines each) and store every
run in the `eval_run` table from [03](03-data-model.md) with the git SHA and config JSON.

### Regression gate

`onubik eval --set miracl-bn --gate` fails if nDCG@10 drops more than 0.5% or p95 rises more than
10% versus the last recorded run. Wire it into CI. A relevance change that cannot be defended by
this command does not merge.

Also keep a **hand-written smoke set** of ~40 queries in both languages with expected top-3 doc
IDs, as `insta` snapshots. Public qrels tell you if you are good in general; the smoke set tells
you if you broke the thing you care about (your own navigational queries).

## Ranking stages

### Stage 0 — query understanding

Covered in [02](02-architecture.md) and [05](05-spell-and-suggest.md). Note that query
understanding is usually worth more than score tuning: correcting a typo or recognising a phrase
moves nDCG far more than changing a field weight from 2.0 to 2.5.

### Stage 1 — retrieval (cheap, over everything)

- BM25 over `title`, `title_exact`, `headings`, `body`, `anchor_in`, `url_text` as a
  `BooleanQuery` of per-field `BoostQuery` — the practical BM25F.
- Starting weights (to be tuned, never trusted): `title 4.0`, `title_exact 6.0`, `headings 2.0`,
  `anchor_in 3.0`, `body 1.0`, `url_text 0.5`.
- Collect **top-k only**, so Tantivy's block-max WAND skipping engages. Never ask for a total
  count on the hot path; render "many results" or an estimate.
- Candidate budget: 1000 per shard, hard deadline per shard, degraded flag if exceeded.
- Filters (`lang`, `site`, `published`) applied over columnar fast fields.
- Bangla + English in one field means a single query hits both; a soft boost for
  `lang == detected_query_lang` handles routing without excluding anything.

### Stage 1.5 — collapse

Keep the best chunk per `doc_id64`, retain up to 3 runners-up for the "more sections" UI, and
apply simple site diversity (at most N results from one `site` in the top 10) before reranking.

### Stage 2 — rerank (expensive, over ~100)

The `Reranker` trait in `onubik-core`:

```
trait Reranker {
    fn rerank(&self, query: &QueryContext, cands: &mut [Candidate]) -> Result<()>;
}
```

v1 implementation is a hand-tuned linear model over explicit features — fast, debuggable, and
it produces the exact feature vectors a learned model will later need:

| Feature | Signal |
|---------|--------|
| BM25 per field | base relevance |
| min-window span of query terms in the chunk | proximity — terms close together mean a real match |
| ordered-phrase match (exact / sloppy) | strong precision signal |
| coverage: fraction of query terms matched | penalises partial matches |
| exact title match, title prefix match | navigational intent |
| `static_rank`, `log(1 + inlink_count)` | document quality |
| recency decay on `published` | freshness, weighted per query class |
| `chunk_ord` | early sections are usually more representative |
| language match with query | mixed-corpus routing |
| chunk length deviation from the mean | penalises stubs and walls of text |
| `site` prior | per-source trust, learned from clicks later |

Because every feature is computed and *logged* for the top candidates, swapping the linear model
for LambdaMART/ONNX later is a training job, not a redesign. That is the whole point of the
"reranker hook" decision in [01](01-scope-and-constraints.md).

### Stage 3 — presentation

Query-biased snippets ([07](07-cache-view.md)), highlighted; breadcrumb from `heading_path`;
clickable `canonical_uri`; cache link; `?explain=1`.

## Explain mode

`/search?q=…&explain=1` returns, per result: the BM25 explain tree from Tantivy, every rerank
feature with its weight and contribution, the chunk that won, and the runners-up. Build this in
Phase 5, not later. Relevance debugging without it is guesswork, and it is also the single best
source of blog screenshots.

## Things that will move the number, in rough order of payoff

1. Fixing tokenization/normalization bugs (always first, always bigger than expected)
2. Spelling correction and transliteration (turns zero-result queries into results)
3. Phrase and proximity scoring
4. Indexing inbound anchor text
5. Chunking at the right granularity
6. Field weight tuning
7. Static rank / inlink score
8. Near-duplicate collapsing (a top 10 of five copies of one page reads as broken)
9. Site diversity
10. A learned reranker — last, because it needs 1–9 to be right and needs click data

## Explicitly deferred

- Embeddings / hybrid retrieval with reciprocal rank fusion. Right design for later; the
  `Reranker` trait plus a `VectorIndex` trait is where it will attach. Not on 8 GB RAM at
  corpus scale.
- Learned sparse retrieval (SPLADE-style), which would need a model at index time.
- Personalisation. No users, no sessions, no need.
