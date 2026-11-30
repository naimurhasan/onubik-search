use std::collections::HashMap;

use anyhow::{Context, Result};
use rusqlite::{params, Connection, OptionalExtension};

use crate::config::Paths;
use crate::store::pack::Location;
use crate::types::{Doc, DocId};

const SECONDARY_INDEXES: &[(&str, &str)] = &[
    ("document_pk", "CREATE UNIQUE INDEX IF NOT EXISTS document_pk ON document(doc_id);"),
    ("link_dst_key", "CREATE INDEX IF NOT EXISTS link_dst_key ON link(dst_key);"),
    ("link_dst_doc", "CREATE INDEX IF NOT EXISTS link_dst_doc ON link(dst_doc_id);"),
    ("document_canonical", "CREATE INDEX IF NOT EXISTS document_canonical ON document(canonical_uri);"),
    ("document_uri_key", "CREATE INDEX IF NOT EXISTS document_uri_key ON document(uri_key);"),
    ("document_content", "CREATE INDEX IF NOT EXISTS document_content ON document(content_hash);"),
    ("document_simhash", "CREATE INDEX IF NOT EXISTS document_simhash ON document(simhash);"),
    ("chunk_doc_ord", "CREATE UNIQUE INDEX IF NOT EXISTS chunk_doc_ord ON chunk(doc_id, ord);"),
    ("chunk_doc", "CREATE INDEX IF NOT EXISTS chunk_doc ON chunk(doc_id);"),
];

pub struct SourceMeta {
    pub kind: String,
    pub name: String,
    pub home_url: String,
    pub url_template: String,
    pub licence: String,
    pub attribution: String,
    pub snapshot_at: i64,
}

#[derive(Debug, Clone)]
pub struct DocRow {
    pub doc_id: DocId,
    pub title: String,
    pub canonical_uri: String,
    pub lang: String,
    pub static_rank: f64,
    pub anchor_in: String,
    pub location: Location,
    pub snapshot_at: i64,
    pub noarchive: bool,
    pub source_name: String,
    pub licence: String,
    pub attribution: String,
    pub allow_cache: bool,
}

#[derive(Debug, Clone)]
pub struct ChunkRow {
    pub chunk_id: i64,
    pub ord: u32,
    pub heading_path: String,
    pub anchor: String,
    pub start_byte: usize,
    pub end_byte: usize,
    pub lang: String,
    pub token_count: u32,
}

#[derive(Debug, Default, Clone, Copy)]
pub struct LinkCompaction {
    pub before: i64,
    pub kept: i64,
}

pub struct Catalog {
    conn: Connection,
}

impl Catalog {
    pub fn open(paths: &Paths) -> Result<Self> {
        let conn = Connection::open(paths.catalog())?;
        conn.execute_batch(include_str!("schema.sql"))?;
        Ok(Self { conn })
    }

    pub fn tune_for_bulk(&self) -> Result<()> {
        self.conn.execute_batch(
            "PRAGMA synchronous = OFF;
             PRAGMA foreign_keys = OFF;
             PRAGMA cache_size = -1500000;
             PRAGMA temp_store = MEMORY;",
        )?;
        Ok(())
    }

    pub fn build_indexes(&self) -> Result<()> {
        let compacted = self.links_compacted()?;
        for (name, create) in SECONDARY_INDEXES {
            if compacted && *name == "link_dst_key" {
                continue;
            }
            self.conn.execute_batch(create).with_context(|| format!("creating {name}"))?;
        }
        Ok(())
    }

    pub fn drop_indexes(&self) -> Result<()> {
        for (name, _) in SECONDARY_INDEXES {
            self.conn
                .execute_batch(&format!("DROP INDEX IF EXISTS {name};"))
                .with_context(|| format!("dropping {name}"))?;
        }
        Ok(())
    }

    pub fn load_seen(&self) -> Result<crate::ingest::dedup::Seen> {
        let n: i64 = self
            .conn
            .query_row("SELECT COUNT(*) FROM document", [], |r| r.get(0))?;
        let mut seen = crate::ingest::dedup::Seen::with_capacity(n.max(0) as usize);
        let mut stmt = self
            .conn
            .prepare("SELECT content_hash, simhash, doc_id FROM document WHERE dupe_of IS NULL")?;
        let mut rows = stmt.query([])?;
        while let Some(row) = rows.next()? {
            let hash: Vec<u8> = row.get(0)?;
            let fingerprint: i64 = row.get(1)?;
            let id: Vec<u8> = row.get(2)?;
            if let (Ok(h), Ok(d)) = (
                <Vec<u8> as TryInto<[u8; 32]>>::try_into(hash),
                <Vec<u8> as TryInto<DocId>>::try_into(id),
            ) {
                seen.remember(h, fingerprint as u64, d);
            }
        }
        Ok(seen)
    }

    pub fn open_readonly(paths: &Paths) -> Result<Self> {
        let conn = Connection::open(paths.catalog())?;
        conn.execute_batch("PRAGMA query_only = ON;")?;
        Ok(Self { conn })
    }

    pub fn upsert_source(&self, meta: &SourceMeta) -> Result<i64> {
        self.conn.execute(
            "INSERT INTO source (kind, name, home_url, url_template, licence, attribution, snapshot_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)
             ON CONFLICT(name) DO UPDATE SET
                 snapshot_at  = excluded.snapshot_at,
                 url_template = excluded.url_template",
            params![
                meta.kind,
                meta.name,
                meta.home_url,
                meta.url_template,
                meta.licence,
                meta.attribution,
                meta.snapshot_at
            ],
        )?;
        let id: i64 = self.conn.query_row(
            "SELECT source_id FROM source WHERE name = ?1",
            params![meta.name],
            |r| r.get(0),
        )?;
        Ok(id)
    }

    pub fn begin(&self) -> Result<()> {
        self.conn.execute_batch("BEGIN IMMEDIATE;")?;
        Ok(())
    }

    pub fn commit(&self) -> Result<()> {
        self.conn.execute_batch("COMMIT;")?;
        Ok(())
    }

    pub fn insert_doc(
        &self,
        source_id: i64,
        doc: &Doc,
        loc: Location,
        snapshot_at: i64,
        dupe_of: Option<DocId>,
    ) -> Result<()> {
        let total_tokens: u32 = doc.chunks.iter().map(|c| c.token_count).sum();
        let mut doc_stmt = self.conn.prepare_cached(
            "INSERT OR REPLACE INTO document
             (doc_id, source_id, uri, canonical_uri, uri_key, title, lang, byte_len, token_count,
              content_hash, simhash, dupe_of, pack_id, pack_offset, pack_len, snapshot_at)
             VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13,?14,?15,?16)",
        )?;
        doc_stmt.execute(
            params![
                &doc.id[..],
                source_id,
                doc.uri,
                doc.canonical_uri,
                doc.uri_key,
                doc.title,
                doc.lang,
                doc.body.len() as i64,
                total_tokens as i64,
                &doc.content_hash[..],
                doc.simhash as i64,
                dupe_of.map(|d| d.to_vec()),
                loc.pack_id,
                loc.offset as i64,
                loc.len as i64,
                snapshot_at,
            ],
        )?;
        if dupe_of.is_some() {
            return Ok(());
        }
        let mut chunk_stmt = self.conn.prepare_cached(
            "INSERT INTO chunk
             (doc_id, ord, heading_path, anchor, start_byte, end_byte, lang, token_count)
             VALUES (?1,?2,?3,?4,?5,?6,?7,?8)",
        )?;
        for c in &doc.chunks {
            chunk_stmt.execute(params![
                &doc.id[..],
                c.ord,
                c.heading_path,
                c.anchor,
                c.start as i64,
                c.end as i64,
                c.lang,
                c.token_count,
            ])?;
        }
        let mut link_stmt = self.conn.prepare_cached(
            "INSERT INTO link (src_doc_id, dst_key, anchor_text) VALUES (?1,?2,?3)",
        )?;
        for l in crate::store::links::unique(&doc.links) {
            link_stmt.execute(params![&doc.id[..], l.dst_key, l.anchor])?;
        }
        Ok(())
    }

    pub fn links_compacted(&self) -> Result<bool> {
        Ok(!has_column(&self.conn, "link", "dst_key")?)
    }

    pub fn compact_links(&self) -> Result<LinkCompaction> {
        if self.links_compacted()? {
            return Ok(LinkCompaction::default());
        }
        let before = self.link_count()?;
        self.conn.execute_batch(
            "DROP INDEX IF EXISTS link_dst_key;
             DROP INDEX IF EXISTS link_dst_doc;

             CREATE TABLE link_slim (
               src_doc_id BLOB NOT NULL,
               dst_doc_id BLOB NOT NULL
             );

             INSERT INTO link_slim (src_doc_id, dst_doc_id)
                  SELECT src_doc_id, dst_doc_id FROM link WHERE dst_doc_id IS NOT NULL;

             DROP TABLE link;
             ALTER TABLE link_slim RENAME TO link;",
        )?;
        let kept = self.link_count()?;
        Ok(LinkCompaction { before, kept })
    }

    pub fn link_count(&self) -> Result<i64> {
        Ok(self
            .conn
            .query_row("SELECT COUNT(*) FROM link", [], |r| r.get(0))?)
    }

    pub fn vacuum(&self) -> Result<()> {
        self.conn.execute_batch("PRAGMA temp_store = FILE;")?;
        self.conn
            .execute_batch("VACUUM;")
            .context("vacuuming the catalog")?;
        Ok(())
    }

    pub fn resolve_links(&self) -> Result<usize> {
        if self.links_compacted()? {
            anyhow::bail!("links are already compacted; dst_key is gone and cannot be re-resolved");
        }
        self.build_indexes()?;
        self.conn.execute_batch(
            "UPDATE link SET dst_doc_id = d.doc_id
                 FROM document d
                WHERE d.uri_key = link.dst_key AND link.dst_doc_id IS NULL;

             UPDATE document SET inlink_count = 0, anchor_in = '';

             UPDATE document SET inlink_count = c.n
                 FROM (SELECT dst_doc_id AS id, COUNT(*) AS n
                         FROM link WHERE dst_doc_id IS NOT NULL
                        GROUP BY dst_doc_id) AS c
                WHERE c.id = document.doc_id;

             UPDATE document SET static_rank = inlink_count;

             UPDATE document SET anchor_in = a.txt
                 FROM (SELECT id, GROUP_CONCAT(anchor_text, ' ') AS txt
                         FROM (SELECT dst_doc_id AS id, anchor_text,
                                      ROW_NUMBER() OVER (PARTITION BY dst_doc_id
                                                             ORDER BY anchor_text) AS rn
                                 FROM (SELECT DISTINCT dst_doc_id, anchor_text
                                         FROM link
                                        WHERE dst_doc_id IS NOT NULL AND anchor_text <> ''))
                        WHERE rn <= 32
                        GROUP BY id) AS a
                WHERE a.id = document.doc_id;",
        )?;
        let n: i64 = self.conn.query_row(
            "SELECT COUNT(*) FROM link WHERE dst_doc_id IS NOT NULL",
            [],
            |r| r.get(0),
        )?;
        Ok(n as usize)
    }

    pub fn generation_counts(&self, gen: u32) -> Result<Option<i64>> {
        Ok(self
            .conn
            .query_row(
                "SELECT doc_count FROM generation WHERE gen = ?1",
                params![gen],
                |r| r.get(0),
            )
            .optional()?)
    }

    pub fn doc_count(&self) -> Result<i64> {
        Ok(self.conn.query_row(
            "SELECT COUNT(*) FROM document WHERE dupe_of IS NULL",
            [],
            |r| r.get(0),
        )?)
    }

    pub fn chunk_count(&self) -> Result<i64> {
        Ok(self
            .conn
            .query_row("SELECT COUNT(*) FROM chunk", [], |r| r.get(0))?)
    }

    pub fn max_pack_id(&self) -> Result<u32> {
        let v: Option<i64> = self
            .conn
            .query_row("SELECT MAX(pack_id) FROM document", [], |r| r.get(0))
            .optional()?
            .flatten();
        Ok(v.unwrap_or(1) as u32)
    }

    pub fn checkpoint(&self, source_id: i64, part: &str) -> Result<i64> {
        let v: Option<i64> = self
            .conn
            .query_row(
                "SELECT cursor FROM ingest_checkpoint WHERE source_id = ?1 AND part = ?2",
                params![source_id, part],
                |r| r.get(0),
            )
            .optional()?;
        Ok(v.unwrap_or(0))
    }

    pub fn set_checkpoint(&self, source_id: i64, part: &str, cursor: i64) -> Result<()> {
        self.conn.execute(
            "INSERT INTO ingest_checkpoint (source_id, part, cursor) VALUES (?1,?2,?3)
             ON CONFLICT(source_id, part) DO UPDATE SET cursor = excluded.cursor",
            params![source_id, part, cursor],
        )?;
        Ok(())
    }

    pub fn for_each_doc<F>(&self, mut f: F) -> Result<()>
    where
        F: FnMut(DocRow, Vec<ChunkRow>) -> Result<()>,
    {
        let mut docs = self.conn.prepare(
            "SELECT d.doc_id, d.title, d.canonical_uri, d.lang, d.static_rank, d.anchor_in,
                    d.pack_id, d.pack_offset, d.pack_len, d.snapshot_at, d.noarchive,
                    s.name, s.licence, s.attribution, s.allow_cache
             FROM document d JOIN source s ON s.source_id = d.source_id
             WHERE d.dupe_of IS NULL ORDER BY d.rowid",
        )?;
        let mut chunks = self.conn.prepare(
            "SELECT chunk_id, doc_id, ord, heading_path, anchor, start_byte, end_byte,
                    lang, token_count
             FROM chunk ORDER BY chunk_id",
        )?;
        let mut chunk_rows = chunks.query([])?;
        let mut held: HashMap<DocId, Vec<ChunkRow>> = HashMap::new();
        let mut carry: Option<(DocId, ChunkRow)> = None;
        let mut drained = false;

        let mut rows = docs.query([])?;
        while let Some(row) = rows.next()? {
            let doc = doc_row(row)?;
            while !held.contains_key(&doc.doc_id) && !drained {
                match next_chunk_group(&mut chunk_rows, &mut carry)? {
                    Some((id, group)) => {
                        held.entry(id).or_default().extend(group);
                    }
                    None => drained = true,
                }
            }
            let mut group = held.remove(&doc.doc_id).unwrap_or_default();
            group.sort_by_key(|c| c.ord);
            f(doc, group)?;
        }
        Ok(())
    }

    pub fn chunks_of(&self, doc_id: &DocId) -> Result<Vec<ChunkRow>> {
        let mut stmt = self.conn.prepare_cached(
            "SELECT chunk_id, doc_id, ord, heading_path, anchor, start_byte, end_byte,
                    lang, token_count
             FROM chunk WHERE doc_id = ?1 ORDER BY ord",
        )?;
        let out = stmt
            .query_map(params![&doc_id[..]], |r| Ok(chunk_row(r)))?
            .collect::<Result<Vec<_>, _>>()?;
        Ok(out.into_iter().flatten().collect())
    }

    pub fn chunk(&self, chunk_id: i64) -> Result<Option<(ChunkRow, DocRow)>> {
        let mut stmt = self.conn.prepare_cached(
            "SELECT c.chunk_id, c.doc_id, c.ord, c.heading_path, c.anchor, c.start_byte,
                    c.end_byte, c.lang, c.token_count,
                    d.doc_id, d.title, d.canonical_uri, d.lang, d.static_rank, d.anchor_in,
                    d.pack_id, d.pack_offset, d.pack_len, d.snapshot_at, d.noarchive,
                    s.name, s.licence, s.attribution, s.allow_cache
             FROM chunk c
             JOIN document d ON d.doc_id = c.doc_id
             JOIN source s ON s.source_id = d.source_id
             WHERE c.chunk_id = ?1",
        )?;
        let found = stmt
            .query_row(params![chunk_id], |r| {
                let chunk = chunk_row(r);
                Ok((chunk, doc_row_at(r, 9)))
            })
            .optional()?;
        match found {
            Some((Ok(c), Ok(d))) => Ok(Some((c, d))),
            _ => Ok(None),
        }
    }

    pub fn doc(&self, doc_id: &DocId) -> Result<Option<DocRow>> {
        let mut stmt = self.conn.prepare_cached(
            "SELECT d.doc_id, d.title, d.canonical_uri, d.lang, d.static_rank, d.anchor_in,
                    d.pack_id, d.pack_offset, d.pack_len, d.snapshot_at, d.noarchive,
                    s.name, s.licence, s.attribution, s.allow_cache
             FROM document d JOIN source s ON s.source_id = d.source_id
             WHERE d.doc_id = ?1",
        )?;
        let row = stmt
            .query_row(params![&doc_id[..]], |r| Ok(doc_row(r)))
            .optional()?;
        Ok(row.transpose()?)
    }

    pub fn record_generation(&self, gen: u32, path: &str, docs: i64, bytes: i64) -> Result<()> {
        self.conn.execute(
            "INSERT OR REPLACE INTO generation (gen, path, doc_count, bytes, built_at, state)
             VALUES (?1,?2,?3,?4,?5,'live')",
            params![gen, path, docs, bytes, now()],
        )?;
        Ok(())
    }

    pub fn log_query(
        &self,
        raw: &str,
        corrected: Option<&str>,
        mode: &str,
        n: usize,
        took_us: u64,
    ) -> Result<()> {
        self.conn.execute(
            "INSERT INTO query_log (ts, raw, corrected, mode, n_results, took_us)
             VALUES (?1,?2,?3,?4,?5,?6)",
            params![now(), raw, corrected, mode, n as i64, took_us as i64],
        )?;
        Ok(())
    }
}

fn doc_row(r: &rusqlite::Row) -> rusqlite::Result<DocRow> {
    doc_row_at(r, 0)
}

fn doc_row_at(r: &rusqlite::Row, base: usize) -> rusqlite::Result<DocRow> {
    let raw: Vec<u8> = r.get(base)?;
    let mut doc_id = [0u8; 16];
    doc_id.copy_from_slice(&raw[..16]);
    Ok(DocRow {
        doc_id,
        title: r.get(base + 1)?,
        canonical_uri: r.get(base + 2)?,
        lang: r.get(base + 3)?,
        static_rank: r.get(base + 4)?,
        anchor_in: r.get(base + 5)?,
        location: Location {
            pack_id: r.get(base + 6)?,
            offset: r.get::<_, i64>(base + 7)? as u64,
            len: r.get::<_, i64>(base + 8)? as u32,
        },
        snapshot_at: r.get(base + 9)?,
        noarchive: r.get::<_, i64>(base + 10)? != 0,
        source_name: r.get(base + 11)?,
        licence: r.get(base + 12)?,
        attribution: r.get(base + 13)?,
        allow_cache: r.get::<_, i64>(base + 14)? != 0,
    })
}

fn next_chunk_group(
    rows: &mut rusqlite::Rows,
    carry: &mut Option<(DocId, ChunkRow)>,
) -> Result<Option<(DocId, Vec<ChunkRow>)>> {
    let (id, first) = match carry.take() {
        Some(pair) => pair,
        None => match rows.next()? {
            Some(row) => (chunk_doc_id(row)?, chunk_row(row)?),
            None => return Ok(None),
        },
    };
    let mut group = vec![first];
    while let Some(row) = rows.next()? {
        let next_id = chunk_doc_id(row)?;
        let chunk = chunk_row(row)?;
        if next_id == id {
            group.push(chunk);
        } else {
            *carry = Some((next_id, chunk));
            break;
        }
    }
    Ok(Some((id, group)))
}

fn has_column(conn: &Connection, table: &str, column: &str) -> Result<bool> {
    let mut stmt = conn.prepare(&format!("PRAGMA table_info({table});"))?;
    let mut rows = stmt.query([])?;
    while let Some(row) = rows.next()? {
        let name: String = row.get(1)?;
        if name == column {
            return Ok(true);
        }
    }
    Ok(false)
}

fn chunk_doc_id(r: &rusqlite::Row) -> Result<DocId> {
    let raw: Vec<u8> = r.get(1)?;
    <Vec<u8> as TryInto<DocId>>::try_into(raw)
        .map_err(|_| anyhow::anyhow!("chunk has a malformed doc_id"))
}

fn chunk_row(r: &rusqlite::Row) -> rusqlite::Result<ChunkRow> {
    Ok(ChunkRow {
        chunk_id: r.get(0)?,
        ord: r.get(2)?,
        heading_path: r.get(3)?,
        anchor: r.get(4)?,
        start_byte: r.get::<_, i64>(5)? as usize,
        end_byte: r.get::<_, i64>(6)? as usize,
        lang: r.get(7)?,
        token_count: r.get(8)?,
    })
}

pub fn now() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::store::pack::Location;
    use crate::types::{Chunk, Doc};

    fn doc(n: u8, chunks: u32) -> Doc {
        Doc {
            id: [n; 16],
            uri: format!("u{n}"),
            canonical_uri: format!("c{n}"),
            uri_key: format!("k{n}"),
            title: format!("t{n}"),
            lang: "bn".into(),
            body: String::new(),
            content_hash: [n; 32],
            simhash: n as u64,
            links: vec![],
            chunks: (0..chunks)
                .map(|ord| Chunk {
                    ord,
                    heading_path: format!("h{n}-{ord}"),
                    anchor: String::new(),
                    start: 0,
                    end: 1,
                    lang: "bn".into(),
                    token_count: 1,
                })
                .collect(),
        }
    }

    fn scratch(name: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir()
            .join(format!("onubik-catalog-{}-{name}", std::process::id()));
        std::fs::remove_dir_all(&dir).ok();
        dir
    }

    fn seeded(dir: &std::path::Path, docs: &[Doc]) -> Catalog {
        let paths = Paths::new(dir);
        paths.ensure().unwrap();
        let catalog = Catalog::open(&paths).unwrap();
        let source_id = catalog
            .upsert_source(&SourceMeta {
                kind: "wikipedia".into(),
                name: "test".into(),
                home_url: String::new(),
                url_template: String::new(),
                licence: String::new(),
                attribution: String::new(),
                snapshot_at: 0,
            })
            .unwrap();
        for d in docs {
            catalog
                .insert_doc(source_id, d, Location { pack_id: 0, offset: 0, len: 1 }, 0, None)
                .unwrap();
        }
        catalog.build_indexes().unwrap();
        catalog
    }

    #[test]
    fn streamed_chunks_match_a_per_document_lookup() {
        let dir = scratch("streamed");
        let docs: Vec<Doc> = (1..=6u8).map(|n| doc(n, n as u32 % 4)).collect();
        let catalog = seeded(&dir, &docs);

        let mut streamed = Vec::new();
        catalog
            .for_each_doc(|d, chunks| {
                streamed.push((d.doc_id, chunks.iter().map(|c| c.ord).collect::<Vec<_>>()));
                Ok(())
            })
            .unwrap();

        for (id, ords) in &streamed {
            let direct: Vec<u32> = catalog.chunks_of(id).unwrap().iter().map(|c| c.ord).collect();
            assert_eq!(ords, &direct, "chunks differ for {}", crate::types::doc_id_hex(id));
        }
        assert_eq!(streamed.len(), docs.len());
    }

    fn linking(n: u8, to: &[&str]) -> Doc {
        let mut d = doc(n, 1);
        d.links = to
            .iter()
            .map(|k| crate::types::Link { dst_key: (*k).into(), anchor: format!("a{n}") })
            .collect();
        d
    }

    #[test]
    fn compaction_keeps_resolved_links_and_drops_dangling_ones() {
        let dir = scratch("compact");
        let catalog = seeded(&dir, &[linking(1, &["k2", "k9"]), linking(2, &["k1"])]);
        catalog.resolve_links().unwrap();
        let ranks: Vec<f64> = catalog
            .conn
            .prepare("SELECT static_rank FROM document ORDER BY rowid")
            .unwrap()
            .query_map([], |r| r.get(0))
            .unwrap()
            .map(|r| r.unwrap())
            .collect();

        let c = catalog.compact_links().unwrap();
        assert_eq!((c.before, c.kept), (3, 2));
        assert!(catalog.links_compacted().unwrap());
        catalog.build_indexes().unwrap();

        let after: Vec<f64> = catalog
            .conn
            .prepare("SELECT static_rank FROM document ORDER BY rowid")
            .unwrap()
            .query_map([], |r| r.get(0))
            .unwrap()
            .map(|r| r.unwrap())
            .collect();
        assert_eq!(ranks, after);
        assert_eq!(ranks, vec![1.0, 1.0]);
        assert!(catalog.resolve_links().is_err());
        assert_eq!(catalog.compact_links().unwrap().kept, 0);
    }

    #[test]
    fn a_document_with_no_chunks_still_yields() {
        let dir = scratch("empty-chunks");
        let catalog = seeded(&dir, &[doc(1, 0), doc(2, 2)]);
        let mut seen = Vec::new();
        catalog
            .for_each_doc(|d, chunks| {
                seen.push((d.title, chunks.len()));
                Ok(())
            })
            .unwrap();
        assert_eq!(seen, vec![("t1".to_string(), 0), ("t2".to_string(), 2)]);
    }
}
