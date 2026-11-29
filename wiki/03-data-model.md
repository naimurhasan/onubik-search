# 03 — Data Model

Three stores, each doing one job.

| Store | Holds | Why not the others |
|-------|-------|--------------------|
| **Blob packfiles** | the document body, once, compressed | too big for SQLite rows, too big for the index |
| **SQLite catalog** | documents, chunks, links, sources, generations, eval, logs | needs joins, constraints and ad-hoc SQL |
| **Tantivy index** | terms → chunks, plus ranking columns | the only thing that can answer a text query fast |

The rule that ties them together: **the index stores no body text.** A search result is
`(chunk_id, score)`. Everything a user sees — title, URL, snippet, cached page — is fetched
afterwards from the catalog and the packfile. One copy of the text, three consumers.

## 1. Blob packfiles

One file per blob is wrong at scale: APFS, ext4 and object stores all punish millions of tiny
files (inode pressure, 4 KB slack per file, slow directory walks, brutal backup). Instead:

```
packs/pack-000001.zst   append-only, sealed at 1 GiB
packs/pack-000002.zst
```

- Each record is an independently compressed zstd frame, so any document can be read with one
  `pread` of `(offset, len)` followed by a single-frame decompress. No index-wide decompression.
- A document's location is `(pack_id, pack_offset, pack_len)`, stored in the catalog.
- Packs are immutable once sealed. Deletes are catalog-level; space is reclaimed by an occasional
  compaction that rewrites live records into new packs.
- Content stored is the **normalized markdown**, not the original HTML/parquet record. It is what
  snippets, the cache view and any future re-chunking read. Keeping the original bytes too would
  double the budget; if fidelity ever matters, add a cold `raw/` pack set behind a flag.
- Compression: zstd level 19 with a trained dictionary per language. A zstd dictionary trained on
  a sample of Bangla markdown is worth a lot on short documents — Bengali UTF-8 is 3 bytes per
  character, and small records are where generic zstd does worst. Measure both in the pilot.

This layout is deliberately the same shape as object storage: `pack_id` becomes an object key,
`(offset, len)` becomes an HTTP range request. Nothing changes but the fetch function.

## 2. SQLite catalog

SQLite in WAL mode, one writer, many readers. It comfortably handles tens of millions of rows
for this access pattern (point lookups by primary key, batch inserts during ingest). The schema
below is deliberately written so the same DDL runs on Postgres with trivial type changes, which
is the Stage-2 migration in [08](08-scaling-path.md).

### Sources

```sql
CREATE TABLE source (
  source_id    INTEGER PRIMARY KEY,
  kind         TEXT    NOT NULL,
  name         TEXT    NOT NULL UNIQUE,
  home_url     TEXT,
  licence      TEXT    NOT NULL,
  attribution  TEXT    NOT NULL,
  allow_cache  INTEGER NOT NULL DEFAULT 1,
  url_template TEXT,
  snapshot_at  INTEGER NOT NULL,
  record_count INTEGER NOT NULL DEFAULT 0
);
```

| Field | Note |
|-------|------|
| `kind` | `dataset`, `site`, `local` |
| `name` | immutable identifier including the dump date, e.g. `wikipedia-bn-20261101` |
| `licence` | SPDX-ish string. Required, not optional — CC BY-SA obliges you to attribute in the cache view |
| `attribution` | the exact credit line rendered on cached pages |
| `allow_cache` | `0` disables the cached snapshot for the whole source (licence or robots) |
| `url_template` | how to rebuild a source URL from a record key, e.g. `https://bn.wikipedia.org/wiki/{title}` |
| `snapshot_at` | the dump's date, so "cached on" is truthful rather than "when I ran ingest" |

### Documents

```sql
CREATE TABLE document (
  doc_id        BLOB    PRIMARY KEY,
  source_id     INTEGER NOT NULL REFERENCES source(source_id),
  uri           TEXT    NOT NULL,
  canonical_uri TEXT    NOT NULL,
  title         TEXT,
  lang          TEXT    NOT NULL,
  mime          TEXT    NOT NULL,
  byte_len      INTEGER NOT NULL,
  token_count   INTEGER NOT NULL,
  content_hash  BLOB    NOT NULL,
  simhash       INTEGER NOT NULL,
  dupe_of       BLOB    REFERENCES document(doc_id),
  pack_id       INTEGER NOT NULL REFERENCES pack(pack_id),
  pack_offset   INTEGER NOT NULL,
  pack_len      INTEGER NOT NULL,
  published_at  INTEGER,
  snapshot_at   INTEGER NOT NULL,
  http_status   INTEGER,
  etag          TEXT,
  noarchive     INTEGER NOT NULL DEFAULT 0,
  inlink_count  INTEGER NOT NULL DEFAULT 0,
  static_rank   REAL    NOT NULL DEFAULT 0,
  shard_id      INTEGER NOT NULL,
  gen_added     INTEGER NOT NULL,
  deleted_at    INTEGER
) WITHOUT ROWID;

CREATE INDEX document_canonical ON document(canonical_uri);
CREATE INDEX document_simhash   ON document(simhash);
CREATE INDEX document_content    ON document(content_hash);
CREATE INDEX document_source     ON document(source_id);
```

| Field | Note |
|-------|------|
| `doc_id` | first 16 bytes of `blake3(canonical_uri)`. Deterministic, so re-ingesting the same document is idempotent; the first 8 bytes are also the `u64` used in the index for collapsing |
| `uri` vs `canonical_uri` | `uri` is where we got it (dataset record, mirror); `canonical_uri` is what the user clicks. They differ more often than you expect, and conflating them is how search engines ship dead links |
| `lang` | `bn`, `en`, `mixed`, `und` — per document; per-chunk language is on `chunk` |
| `content_hash` | exact-duplicate detection |
| `simhash` | 64-bit near-duplicate fingerprint; dupes within 3 bits get folded into `dupe_of` |
| `dupe_of` | non-null means "not indexed, canonical copy is over there" |
| `noarchive` | document opts out of the cached view while staying searchable |
| `static_rank` | precomputed query-independent quality; copied into the index as a columnar field |
| `shard_id` | `doc_id % shard_count`, fixed at ingest so rebuilds are stable |
| `deleted_at` | soft delete; the next generation simply omits it |

### Chunks

```sql
CREATE TABLE chunk (
  chunk_id     INTEGER PRIMARY KEY,
  doc_id       BLOB    NOT NULL REFERENCES document(doc_id),
  ord          INTEGER NOT NULL,
  heading_path TEXT,
  anchor       TEXT,
  start_byte   INTEGER NOT NULL,
  end_byte     INTEGER NOT NULL,
  lang         TEXT    NOT NULL,
  token_count  INTEGER NOT NULL,
  UNIQUE(doc_id, ord)
);
```

`chunk_id` is a dense `u64` and is **the unit indexed by Tantivy**. `start_byte`/`end_byte` are
offsets into the *decompressed* document body, which is what makes snippets and the cache view
cheap: no text is duplicated anywhere, and the cache view can scroll straight to the matching
section. `heading_path` (`"ইতিহাস > ভাষা আন্দোলন"`) is both a ranking signal and the breadcrumb
shown in the result.

### Links — the source-link graph

```sql
CREATE TABLE link (
  src_doc_id  BLOB NOT NULL REFERENCES document(doc_id),
  src_chunk   INTEGER NOT NULL DEFAULT -1,
  dst_uri     TEXT NOT NULL,
  dst_doc_id  BLOB,
  anchor_text TEXT,
  rel         TEXT,
  ord         INTEGER NOT NULL DEFAULT 0,
  PRIMARY KEY (src_doc_id, src_chunk, dst_uri)
) WITHOUT ROWID;

CREATE INDEX link_dst_doc ON link(dst_doc_id);
CREATE INDEX link_dst_uri ON link(dst_uri);
```

This one table pays for itself three times:

1. **Clickable source links with provenance.** Every outbound link in a cached page can be
   rewritten to an absolute URL, and every result can show "cited by 12 pages here".
2. **Anchor text as a ranking field.** The words *other* documents use to link to a page are
   often a better description than the page's own title — this is the single cheapest large
   relevance win available, and it only exists if you store the edges. Inbound anchor text is
   concatenated per document and indexed as the `anchor_in` field.
3. **Static rank.** `inlink_count` and a simple iterative PageRank over this table give a
   query-independent quality score. On Wikipedia-shaped corpora it is a strong signal.

`dst_doc_id` is resolved in a second pass after all documents are ingested (`UPDATE link SET
dst_doc_id = ...` by joining `dst_uri` to `document.canonical_uri`). Unresolved rows are
external links, which is useful information, not an error.

### Operational tables

```sql
CREATE TABLE pack (
  pack_id INTEGER PRIMARY KEY,
  path    TEXT    NOT NULL,
  bytes   INTEGER NOT NULL,
  records INTEGER NOT NULL,
  codec   TEXT    NOT NULL,
  dict_id INTEGER,
  sealed  INTEGER NOT NULL DEFAULT 0
);

CREATE TABLE generation (
  gen        INTEGER NOT NULL,
  shard_id   INTEGER NOT NULL,
  path       TEXT    NOT NULL,
  doc_count  INTEGER NOT NULL,
  bytes      INTEGER NOT NULL,
  built_at   INTEGER NOT NULL,
  state      TEXT    NOT NULL,
  PRIMARY KEY (gen, shard_id)
);

CREATE TABLE ingest_checkpoint (
  source_id INTEGER NOT NULL REFERENCES source(source_id),
  part      TEXT    NOT NULL,
  cursor    INTEGER NOT NULL,
  done      INTEGER NOT NULL DEFAULT 0,
  PRIMARY KEY (source_id, part)
);
```

`ingest_checkpoint` is what turns a 9-hour download+parse into something you can Ctrl-C. Every
adapter commits `(part, cursor)` with its batch, in the same transaction, so a restart resumes
exactly once. Build this in Phase 1, not after the first lost night.

### Evaluation and logs

```sql
CREATE TABLE eval_set (
  set_name TEXT PRIMARY KEY,
  lang     TEXT NOT NULL,
  source   TEXT NOT NULL,
  notes    TEXT
);

CREATE TABLE eval_query (
  qid      TEXT PRIMARY KEY,
  set_name TEXT NOT NULL REFERENCES eval_set(set_name),
  lang     TEXT NOT NULL,
  text     TEXT NOT NULL
);

CREATE TABLE eval_judgment (
  qid    TEXT    NOT NULL REFERENCES eval_query(qid),
  doc_id BLOB    NOT NULL,
  grade  INTEGER NOT NULL,
  PRIMARY KEY (qid, doc_id)
) WITHOUT ROWID;

CREATE TABLE eval_run (
  run_id     INTEGER PRIMARY KEY,
  set_name   TEXT    NOT NULL,
  gen        INTEGER NOT NULL,
  git_sha    TEXT    NOT NULL,
  config     TEXT    NOT NULL,
  ndcg10     REAL    NOT NULL,
  mrr        REAL    NOT NULL,
  recall100  REAL    NOT NULL,
  p50_us     INTEGER NOT NULL,
  p95_us     INTEGER NOT NULL,
  p99_us     INTEGER NOT NULL,
  ran_at     INTEGER NOT NULL
);

CREATE TABLE query_log (
  ts         INTEGER NOT NULL,
  qhash      BLOB    NOT NULL,
  raw        TEXT    NOT NULL,
  lang       TEXT,
  corrected  TEXT,
  mode       TEXT,
  n_results  INTEGER NOT NULL,
  took_us    INTEGER NOT NULL,
  gen        INTEGER NOT NULL,
  degraded   INTEGER NOT NULL DEFAULT 0
);

CREATE TABLE click_log (
  ts       INTEGER NOT NULL,
  qhash    BLOB    NOT NULL,
  doc_id   BLOB    NOT NULL,
  position INTEGER NOT NULL
);
```

`eval_run` is the spine of relevance work: every ranking change writes a row with the git SHA
and the config that produced it, so "did that boost help?" is a SQL query rather than a memory.
`query_log` + `click_log` are not analytics vanity — they are the training data for spelling
ranking, autocomplete weights and, eventually, the learned reranker.

## 3. Tantivy schema

Indexing unit: **one chunk per Tantivy document.**

| Field | Type | Options | Purpose |
|-------|------|---------|---------|
| `chunk_id` | u64 | FAST, STORED | the only stored field; joins back to the catalog |
| `doc_id64` | u64 | FAST | collapse chunks to one result per document |
| `title` | text | `mixed` analyzer, freqs+positions, not stored | highest field boost |
| `title_exact` | text | `minimal` analyzer (no stemming), not stored | exact-title match boost |
| `headings` | text | `mixed`, freqs+positions, not stored | the chunk's heading path |
| `body` | text | `mixed`, freqs+positions, not stored | the chunk text |
| `anchor_in` | text | `mixed`, freqs+positions, not stored | inbound anchor text (document-level, repeated per chunk) |
| `url_text` | text | `minimal`, freqs, not stored | tokenized words from the URL path |
| `lang` | str | FAST | filter + language-match boost |
| `site` | str | FAST | `site:` filter and result diversity |
| `source` | str | FAST | per-dataset filtering and debugging |
| `published` | date | FAST | recency decay, `before:`/`after:` |
| `static_rank` | f64 | FAST | query-independent quality, added at rerank |
| `chunk_ord` | u64 | FAST | position of chunk in document (early chunks score higher) |

Notes that matter:

- **Positions are kept** on `title`, `headings`, `body`, `anchor_in`. They roughly double those
  fields' index size and they are the price of phrase search and proximity scoring — both of
  which are large accuracy wins. `url_text` does not need them.
- **Nothing but `chunk_id` is STORED.** The docstore stays a rounding error. This is the main
  reason the index fits comfortably; it also means a search that returns 10 results touches 10
  packfile ranges, not 10 decompressions of a shared docstore block.
- **One analyzer for both languages** (`mixed`), not `*_bn`/`*_en` field pairs. Per-language
  fields halve your field norms, double your schema, make mixed-script documents (very common in
  Bangla web text) score badly, and force the query planner to guess a language before it can
  search. A script-aware analyzer handles both in one field — see [04](04-text-pipeline.md).
- **Static rank lives in a columnar field, not in the score at index time.** Baking quality into
  BM25 is irreversible; keeping it as a feature lets the reranker reweigh it per query class.
- **Sharding** is `doc_id % shard_count`, fixed at ingest. Start with 8 shards: it matches the
  core count, keeps each segment merge small enough for 8 GB RAM, and makes the scatter-gather
  code path real from day one instead of a someday refactor.

## Sizing checks to run in the pilot

1. `searcher.space_usage()` broken down per field — confirms where bytes actually went.
2. `du -sh` on packs vs index vs catalog, against the model in [01](01-scope-and-constraints.md).
3. Bytes per document and bytes per chunk, per language (Bangla and English will differ).
4. Index build throughput in documents/second and MB/second, with memory high-water mark.
5. zstd ratio with and without a trained dictionary, per language.
