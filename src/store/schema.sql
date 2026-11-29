PRAGMA journal_mode = WAL;
PRAGMA synchronous = NORMAL;
PRAGMA foreign_keys = ON;

CREATE TABLE IF NOT EXISTS source (
  source_id    INTEGER PRIMARY KEY,
  kind         TEXT    NOT NULL,
  name         TEXT    NOT NULL UNIQUE,
  home_url     TEXT,
  url_template TEXT    NOT NULL DEFAULT '',
  licence      TEXT    NOT NULL,
  attribution  TEXT    NOT NULL,
  allow_cache  INTEGER NOT NULL DEFAULT 1,
  snapshot_at  INTEGER NOT NULL,
  record_count INTEGER NOT NULL DEFAULT 0
);

CREATE TABLE IF NOT EXISTS document (
  doc_id        BLOB    PRIMARY KEY,
  source_id     INTEGER NOT NULL REFERENCES source(source_id),
  uri           TEXT    NOT NULL,
  canonical_uri TEXT    NOT NULL,
  uri_key       TEXT    NOT NULL DEFAULT '',
  title         TEXT,
  lang          TEXT    NOT NULL,
  byte_len      INTEGER NOT NULL,
  token_count   INTEGER NOT NULL,
  content_hash  BLOB    NOT NULL,
  simhash       INTEGER NOT NULL,
  dupe_of       BLOB,
  pack_id       INTEGER NOT NULL,
  pack_offset   INTEGER NOT NULL,
  pack_len      INTEGER NOT NULL,
  snapshot_at   INTEGER NOT NULL,
  noarchive     INTEGER NOT NULL DEFAULT 0,
  inlink_count  INTEGER NOT NULL DEFAULT 0,
  static_rank   REAL    NOT NULL DEFAULT 0,
  anchor_in     TEXT    NOT NULL DEFAULT ''
);

CREATE INDEX IF NOT EXISTS document_canonical ON document(canonical_uri);
CREATE INDEX IF NOT EXISTS document_uri_key   ON document(uri_key);
CREATE INDEX IF NOT EXISTS document_content   ON document(content_hash);
CREATE INDEX IF NOT EXISTS document_simhash   ON document(simhash);

CREATE TABLE IF NOT EXISTS chunk (
  chunk_id     INTEGER PRIMARY KEY,
  doc_id       BLOB    NOT NULL REFERENCES document(doc_id),
  ord          INTEGER NOT NULL,
  heading_path TEXT    NOT NULL DEFAULT '',
  anchor       TEXT    NOT NULL DEFAULT '',
  start_byte   INTEGER NOT NULL,
  end_byte     INTEGER NOT NULL,
  lang         TEXT    NOT NULL,
  token_count  INTEGER NOT NULL,
  UNIQUE(doc_id, ord)
);

CREATE INDEX IF NOT EXISTS chunk_doc ON chunk(doc_id);

CREATE TABLE IF NOT EXISTS link (
  src_doc_id  BLOB NOT NULL REFERENCES document(doc_id),
  dst_key     TEXT NOT NULL,
  dst_doc_id  BLOB,
  anchor_text TEXT NOT NULL DEFAULT '',
  PRIMARY KEY (src_doc_id, dst_key)
) WITHOUT ROWID;

CREATE INDEX IF NOT EXISTS link_dst_key ON link(dst_key);
CREATE INDEX IF NOT EXISTS link_dst_doc ON link(dst_doc_id);

CREATE TABLE IF NOT EXISTS ingest_checkpoint (
  source_id INTEGER NOT NULL,
  part      TEXT    NOT NULL,
  cursor    INTEGER NOT NULL,
  done      INTEGER NOT NULL DEFAULT 0,
  PRIMARY KEY (source_id, part)
);

CREATE TABLE IF NOT EXISTS generation (
  gen       INTEGER NOT NULL,
  path      TEXT    NOT NULL,
  doc_count INTEGER NOT NULL,
  bytes     INTEGER NOT NULL,
  built_at  INTEGER NOT NULL,
  state     TEXT    NOT NULL,
  PRIMARY KEY (gen)
);

CREATE TABLE IF NOT EXISTS query_log (
  ts        INTEGER NOT NULL,
  raw       TEXT    NOT NULL,
  corrected TEXT,
  mode      TEXT    NOT NULL,
  n_results INTEGER NOT NULL,
  took_us   INTEGER NOT NULL
);
