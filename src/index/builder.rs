use std::path::Path;

use anyhow::{Context, Result};
use tantivy::{doc, Index, IndexWriter};

use crate::config::Paths;
use crate::index::{dictionary, schema};
use crate::store::catalog::Catalog;
use crate::store::pack::PackReader;

const HEAP: usize = 220_000_000;
const THREADS: usize = 2;
const MIN_DF: u64 = 2;

pub struct BuildStats {
    pub gen: u32,
    pub chunks: u64,
    pub docs: u64,
    pub terms: usize,
    pub index_bytes: u64,
}

pub fn build(paths: &Paths) -> Result<BuildStats> {
    let gen = paths.read_current().unwrap_or(0) + 1;
    let dir = paths.generation(gen);
    if dir.exists() {
        std::fs::remove_dir_all(&dir)?;
    }
    std::fs::create_dir_all(&dir)?;

    let (schema_def, f) = schema::build();
    let index = Index::create_in_dir(&dir, schema_def)?;
    schema::register_tokenizers(&index);
    let mut writer: IndexWriter = index.writer_with_num_threads(THREADS, HEAP)?;

    let catalog = Catalog::open(paths)?;
    let packs = PackReader::new(paths);
    let mut chunks_added = 0u64;
    let mut docs_added = 0u64;

    catalog.for_each_doc(|docrow, chunkrows| {
        let body = match packs.read(docrow.location) {
            Ok(b) => b,
            Err(e) => {
                tracing::warn!("skipping doc, pack read failed: {e}");
                return Ok(());
            }
        };
        let doc_id64 = u64::from_le_bytes(docrow.doc_id[..8].try_into().unwrap());
        for c in &chunkrows {
            let text = match body.get(c.start_byte..c.end_byte) {
                Some(t) => t,
                None => continue,
            };
            writer.add_document(doc!(
                f.chunk_id => c.chunk_id as u64,
                f.doc_id64 => doc_id64,
                f.chunk_ord => c.ord as u64,
                f.static_rank => (1.0 + docrow.static_rank.max(0.0)).ln(),
                f.title => docrow.title.clone(),
                f.title_exact => docrow.title.clone(),
                f.headings => c.heading_path.clone(),
                f.body => text.to_string(),
                f.anchor_in => docrow.anchor_in.clone(),
                f.lang => c.lang.clone(),
            ))?;
            chunks_added += 1;
        }
        docs_added += 1;
        if docs_added % 5000 == 0 {
            tracing::info!("indexed {docs_added} documents, {chunks_added} chunks");
        }
        Ok(())
    })?;

    writer.commit()?;
    writer.wait_merging_threads()?;

    let fst_dir = paths.fst(gen);
    std::fs::create_dir_all(&fst_dir)?;
    tracing::info!("writing dictionaries from the index term dictionary");
    let kept = dictionary::write(&index, &[f.body, f.title], &fst_dir, MIN_DF)?;

    let index_bytes = dir_size(&dir)?;
    catalog.record_generation(
        gen,
        &dir.to_string_lossy(),
        docs_added as i64,
        index_bytes as i64,
    )?;
    paths.write_current(gen)?;

    Ok(BuildStats {
        gen,
        chunks: chunks_added,
        docs: docs_added,
        terms: kept,
        index_bytes,
    })
}

fn dir_size(dir: &Path) -> Result<u64> {
    let mut total = 0u64;
    for entry in std::fs::read_dir(dir)? {
        let entry = entry?;
        let meta = entry.metadata()?;
        total += if meta.is_dir() {
            dir_size(&entry.path())?
        } else {
            meta.len()
        };
    }
    Ok(total)
}

pub fn open_current(paths: &Paths) -> Result<(Index, crate::index::schema::Fields, u32)> {
    let gen = paths
        .read_current()
        .context("no index generation; run `onubik build` first")?;
    let index = Index::open_in_dir(paths.generation(gen))?;
    schema::register_tokenizers(&index);
    let fields = schema::fields_of(&index.schema())?;
    Ok((index, fields, gen))
}
