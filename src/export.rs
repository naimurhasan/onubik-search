use std::io::{BufWriter, Write};
use std::path::Path;

use anyhow::Result;
use serde::Serialize;

use crate::config::Paths;
use crate::store::catalog::Catalog;
use crate::store::pack::PackReader;
use crate::types::doc_id_hex;

#[derive(Serialize)]
struct Record {
    id: String,
    title: String,
    url: String,
    lang: String,
    rank: f64,
    body: String,
}

#[derive(Debug, Default)]
pub struct ExportStats {
    pub written: u64,
    pub bytes: u64,
}

pub fn jsonl(paths: &Paths, out: &Path, limit: Option<u64>, lang: Option<&str>) -> Result<ExportStats> {
    let catalog = Catalog::open_readonly(paths)?;
    let packs = PackReader::new(paths);
    let file = std::fs::File::create(out)?;
    let mut writer = BufWriter::with_capacity(1 << 20, file);
    let mut stats = ExportStats::default();

    catalog.for_each_doc(|doc, _| {
        if limit.is_some_and(|n| stats.written >= n) {
            return Ok(());
        }
        if lang.is_some_and(|l| l != doc.lang) {
            return Ok(());
        }
        let record = Record {
            id: doc_id_hex(&doc.doc_id),
            title: doc.title,
            url: doc.canonical_uri,
            lang: doc.lang,
            rank: doc.static_rank,
            body: packs.read(doc.location)?,
        };
        let line = serde_json::to_vec(&record)?;
        writer.write_all(&line)?;
        writer.write_all(b"\n")?;
        stats.written += 1;
        stats.bytes += line.len() as u64 + 1;
        if stats.written % 25_000 == 0 {
            tracing::info!("exported {} documents", stats.written);
        }
        Ok(())
    })?;

    writer.flush()?;
    Ok(stats)
}
