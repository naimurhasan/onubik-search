# 08 — Scaling Path: 90 GB → TB → PB

The point of this section is that the **code shape does not change** across these stages. Each
stage is a deployment and storage change made possible by seams chosen now, at zero cost.

## Stage 1 — one laptop, ≤ 90 GB (what you are building)

- One `build` process, one `serve` process, same directory.
- 8 shards, local NVMe, `MmapDirectory`, page cache does the caching.
- SQLite catalog, WAL mode.
- Scatter-gather across shards with rayon, per-shard deadline, degraded-result flag.

Even at this size, build the scatter-gather and the generation manifest for real. They are the
two things that cost nothing now and cost a rewrite later.

## Stage 2 — one box, 1–10 TB

What changes:

- `serve` and `build` become separate deployments on separate machines sharing storage.
- Shard count rises to 64–256. Shards are *independent index directories*, so the only change is
  config and a manifest with more rows.
- The scatter-gather call becomes a network call: the broker already merges partial top-k from N
  sources with deadlines; replace the in-process shard searcher with a gRPC client behind the
  same trait.
- SQLite → Postgres for the catalog. The DDL in [03](03-data-model.md) is written to port with
  type substitutions only. Keep the hot `chunk_id → (doc_id, pack location, offsets)` lookup
  behind the `Catalog` trait so it can move to an embedded KV (`redb`/`fjall`) or a cache without
  touching callers.
- Packfiles move to a shared volume; the reader already speaks `(pack_id, offset, len)`.
- Builds become partitioned batch jobs keyed by `ingest_checkpoint`, already idempotent.

Nothing above is a redesign. That is the test of whether Stage 1 was built right.

## Stage 3 — 10 TB to PB: decouple compute from storage

The architecture that works at this size is well-established and, conveniently, is built on
Tantivy: **Quickwit**. Treat it as the north star, and keep the option of either migrating to it
or implementing its pattern.

The pattern:

1. **Splits.** A sealed, self-describing index shard (segments + metadata in one file) is the
   unit of storage. Indexers produce splits and upload them to object storage (S3/R2/GCS).
   Splits are immutable, so they can be cached, copied and deleted without coordination.
2. **Object storage is the source of truth.** Nothing durable lives on a searcher's disk. Storage
   cost drops by an order of magnitude versus block storage, and you can hold a petabyte without
   owning a petabyte of SSD.
3. **Stateless searchers with a hot cache.** A searcher fetches only the byte ranges it needs —
   term dictionary, then the specific posting lists — over HTTP range requests, caching them on
   local NVMe and in memory. A query touches megabytes, not terabytes. Searchers can be scaled,
   killed and replaced freely.
4. **A metastore** (Postgres or a file in object storage) holds the split list and per-split
   metadata: time range, languages, sources, doc count, term-dictionary offsets.
5. **Split pruning before fetching anything.** This is what makes PB-scale queries possible:
   `lang:bn AND published > 2024` can eliminate 99% of splits from metadata alone. Choose your
   splitting key to maximise prunability — time is the usual answer, language and source are good
   secondary ones.
6. **Indexers scale horizontally** off a partitioned queue (Kafka/Pulsar/SQS), each owning a
   partition, each producing splits independently. Build throughput becomes a money question
   rather than an architecture question.

### The two seams that make Stage 3 reachable

1. **`Directory`.** Tantivy's `Directory` trait is the entire abstraction over where index bytes
   live. Implementing an object-store-backed, range-reading, locally-caching `Directory` is a
   contained project. Keeping `MmapDirectory` mentioned in exactly one module (`onubik-index`) is
   what keeps it contained. Violate this and object storage becomes a rewrite.
2. **Blob location as `(pack_id, offset, len)`.** Already an object key plus an HTTP range. The
   packfile decision in [03](03-data-model.md) is an object-storage decision disguised as a
   filesystem one — which is also why one-file-per-blob was rejected: a billion-object bucket is
   slow and expensive to list, migrate or bill.

### Costs that dominate at each scale

| Scale | Dominant cost | Consequence |
|-------|---------------|-------------|
| 90 GB | your attention | optimise for debuggability: explain mode, chunk view, eval harness |
| 1–10 TB | index build time | idempotent resumable builds; never rebuild what you can incrementally add |
| PB | storage + fetch volume | prunable splits, aggressive caching, cold-tier the old splits |

## Latency at scale

Shards grow the *fan-out*, not the per-shard work — that is why sharding works. But fan-out has
its own tax: with 256 shards, your p99 is roughly the p99 of the *slowest* shard, so tail latency
compounds. Standard mitigations, all worth designing in now:

- **Per-shard deadline** with partial results and an explicit `degraded` flag (the API field
  exists from day one, not retrofitted).
- **Hedged requests** to a replica once a shard exceeds its p95.
- **Split pruning** so fan-out is smaller than the shard count.
- **Query cache** keyed by `(normalized_query, filters, generation)`. Generation-keyed means a
  new index generation invalidates the cache for free — no stale-cache class of bug.
- **Top-k everywhere.** Never count, never sort the full result set, never fetch a field you do
  not render.

## Target segment and shard sizes

| Unit | Target | Why |
|------|--------|-----|
| segment | 2–8 GB | small enough to merge within RAM, big enough that term dictionaries amortise |
| shard / split | 20–50 GB | merge headroom on one machine; reasonable object-storage fetch granularity |
| pack file | 1 GiB | sequential write friendly, small enough to compact individually |

Avoid one giant segment per shard: it kills merge parallelism, makes every rebuild all-or-nothing,
and removes the skipping benefit of per-segment metadata.
