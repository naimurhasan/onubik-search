pub mod dedup;
pub mod entity;
pub mod prepare;
pub mod source;
pub mod wikipedia;

use std::fs::File;
use std::io::BufReader;
use std::path::Path;
use std::time::Instant;

use anyhow::Result;
use bzip2::read::MultiBzDecoder;

use crate::config::Paths;
use crate::store::catalog::{now, Catalog};
use crate::store::pack::{self, PackWriter};
use crate::types::Doc;

const BATCH: usize = 5000;
const COMPRESSED_BUF: usize = 32 << 20;
const PAR_BATCH: usize = 256;
const MAX_WORKERS: usize = 8;
const DECODED_BUF: usize = 8 << 20;

pub struct IngestStats {
    pub seen: u64,
    pub stored: u64,
    pub skipped_short: u64,
    pub skipped_dupe: u64,
    pub skipped_broken: u64,
    pub elapsed_s: u64,
    pub stages: Vec<(&'static str, u64)>,
}

#[derive(Default)]
struct Timers {
    markdown: u128,
    hash: u128,
    chunk: u128,
    simhash: u128,
    compress: u128,
    catalog: u128,
}

impl Timers {
    fn report(&self) -> Vec<(&'static str, u64)> {
        vec![
            ("markdown+norm", (self.markdown / 1000) as u64),
            ("hash", (self.hash / 1000) as u64),
            ("chunk+simhash", (self.chunk / 1000) as u64),
            ("simhash", (self.simhash / 1000) as u64),
            ("compress", (self.compress / 1000) as u64),
            ("catalog", (self.catalog / 1000) as u64),
        ]
    }
}

macro_rules! timed {
    ($slot:expr, $body:expr) => {{
        let t = Instant::now();
        let value = $body;
        $slot += t.elapsed().as_nanos();
        value
    }};
}

pub fn wikipedia_dump(paths: &Paths, dump: &Path, limit: Option<u64>) -> Result<IngestStats> {
    paths.ensure()?;
    let catalog = Catalog::open(paths)?;
    catalog.tune_for_bulk()?;
    tracing::info!("dropping secondary indexes for the load");
    catalog.drop_indexes()?;
    let dump_name = dump
        .file_name()
        .map(|s| s.to_string_lossy().to_string())
        .unwrap_or_default();
    let meta = source::for_dump(&dump_name);
    let url_template = meta.url_template.clone();
    tracing::info!("source {} -> {}", meta.name, meta.url_template);
    let source_id = catalog.upsert_source(&meta)?;
    let part = dump
        .file_name()
        .map(|s| s.to_string_lossy().to_string())
        .unwrap_or_else(|| "dump".into());
    let resume_from = catalog.checkpoint(source_id, &part)?;
    if resume_from > 0 {
        tracing::info!("resuming after page id {resume_from}");
    }

    let mut writer = PackWriter::open(paths, catalog.max_pack_id()?)?;
    let snapshot_at = now();
    let started = Instant::now();
    let mut stats = IngestStats {
        seen: 0,
        stored: 0,
        skipped_short: 0,
        skipped_dupe: 0,
        skipped_broken: 0,
        elapsed_s: 0,
        stages: Vec::new(),
    };
    let mut timers = Timers::default();
    let mut in_batch = 0usize;
    let mut last_id = resume_from;

    let file = File::open(dump)?;
    let compressed = BufReader::with_capacity(COMPRESSED_BUF, file);
    let reader = BufReader::with_capacity(DECODED_BUF, MultiBzDecoder::new(compressed));

    let threads = std::thread::available_parallelism()
        .map(|n| n.get())
        .unwrap_or(4)
        .min(MAX_WORKERS);
    tracing::info!("preparing documents on {threads} worker threads");

    let mut seen = timed!(timers.catalog, catalog.load_seen()?);
    tracing::info!("loaded {} known documents for duplicate detection", seen.len());

    let mut pending: Vec<wikipedia::Page> = Vec::with_capacity(PAR_BATCH);
    catalog.begin()?;

    let flush = |pending: &mut Vec<wikipedia::Page>,
                     stats: &mut IngestStats,
                     timers: &mut Timers,
                     writer: &mut PackWriter,
                     seen: &mut dedup::Seen,
                     in_batch: &mut usize,
                     last_id: i64|
     -> Result<()> {
        if pending.is_empty() {
            return Ok(());
        }
        let prepared = timed!(
            timers.chunk,
            prepare::prepare_all(pending, &url_template, pack::LEVEL, threads)
        );
        pending.clear();

        for outcome in prepared {
            let doc = match outcome {
                prepare::Outcome::Ready(d) => d,
                prepare::Outcome::TooShort => {
                    stats.skipped_short += 1;
                    continue;
                }
                prepare::Outcome::Broken(id, title) => {
                    tracing::warn!("skipping page {id} ({title}): parser panic");
                    stats.skipped_broken += 1;
                    continue;
                }
            };

            let dupe_of = seen.duplicate_of(&doc.content_hash, doc.simhash, &doc.id);
            if dupe_of.is_some() {
                stats.skipped_dupe += 1;
            } else {
                seen.remember(doc.content_hash, doc.simhash, doc.id);
            }

            let loc = timed!(timers.compress, writer.append_compressed(&doc.compressed)?);
            let record = Doc {
                id: doc.id,
                uri: doc.canonical_uri.clone(),
                canonical_uri: doc.canonical_uri,
                uri_key: doc.uri_key,
                title: doc.title,
                lang: doc.lang,
                simhash: doc.simhash,
                content_hash: doc.content_hash,
                links: doc.links,
                chunks: if dupe_of.is_some() { Vec::new() } else { doc.chunks },
                body: doc.body,
            };
            timed!(
                timers.catalog,
                catalog.insert_doc(source_id, &record, loc, snapshot_at, dupe_of)?
            );
            stats.stored += 1;
            *in_batch += 1;
        }

        if *in_batch >= BATCH {
            writer.flush()?;
            catalog.set_checkpoint(source_id, &part, last_id)?;
            catalog.commit()?;
            catalog.begin()?;
            *in_batch = 0;
            tracing::info!(
                "stored {} documents ({} seen, {:.0} docs/s)",
                stats.stored,
                stats.seen,
                stats.stored as f64 / started.elapsed().as_secs_f64().max(0.001)
            );
        }
        Ok(())
    };

    wikipedia::for_each_page(reader, |page| {
        if !page.is_article() || page.id <= resume_from {
            return Ok(true);
        }
        stats.seen += 1;
        last_id = page.id;
        pending.push(page);
        if pending.len() >= PAR_BATCH {
            flush(
                &mut pending,
                &mut stats,
                &mut timers,
                &mut writer,
                &mut seen,
                &mut in_batch,
                last_id,
            )?;
        }
        Ok(limit.map(|l| stats.stored < l).unwrap_or(true))
    })?;
    flush(
        &mut pending,
        &mut stats,
        &mut timers,
        &mut writer,
        &mut seen,
        &mut in_batch,
        last_id,
    )?;

    writer.flush()?;
    catalog.set_checkpoint(source_id, &part, last_id)?;
    catalog.commit()?;
    tracing::info!("building indexes");
    catalog.build_indexes()?;
    tracing::info!("resolving links");
    let resolved = catalog.resolve_links()?;
    tracing::info!("resolved {resolved} internal links");

    stats.elapsed_s = started.elapsed().as_secs();
    stats.stages = timers.report();
    Ok(stats)
}
