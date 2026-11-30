pub mod entity;
pub mod source;
pub mod wikipedia;

use std::fs::File;
use std::io::BufReader;
use std::path::Path;
use std::time::Instant;

use anyhow::Result;
use bzip2::read::MultiBzDecoder;

use crate::chunker::chunk;
use crate::config::Paths;
use crate::simhash::simhash;
use crate::store::catalog::{now, Catalog};
use crate::store::pack::PackWriter;
use crate::text::normalize::normalize;
use crate::text::script::is_bengali;
use crate::types::{doc_id, Doc};
use crate::wikitext::{title_to_key, to_markdown};

const BATCH: usize = 5000;
const COMPRESSED_BUF: usize = 32 << 20;
const DECODED_BUF: usize = 8 << 20;
const MIN_BODY_BYTES: usize = 200;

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

    catalog.begin()?;
    wikipedia::for_each_page(reader, |page| {
        if !page.is_article() || page.id <= resume_from {
            return Ok(true);
        }
        stats.seen += 1;
        last_id = page.id;

        let parsed = timed!(
            timers.markdown,
            std::panic::catch_unwind(|| {
                let (markdown, links) = to_markdown(&page.wikitext);
                (normalize(&markdown), links)
            })
        );
        let (body, links) = match parsed {
            Ok(v) => v,
            Err(_) => {
                tracing::warn!("skipping page {} ({}): parser panic", page.id, page.title);
                stats.skipped_broken += 1;
                return Ok(true);
            }
        };
        if body.len() < MIN_BODY_BYTES {
            stats.skipped_short += 1;
            return Ok(true);
        }

        let uri_key = title_to_key(&page.title);
        let canonical_uri = source::canonical_uri(&url_template, &uri_key);
        let id = doc_id(&canonical_uri);
        let content_hash = timed!(timers.hash, *blake3::hash(body.as_bytes()).as_bytes());
        let dupe_of = timed!(
            timers.catalog,
            catalog.content_seen(&content_hash)?.filter(|d| d != &id)
        );
        if dupe_of.is_some() {
            stats.skipped_dupe += 1;
        }

        let shaped = timed!(
            timers.chunk,
            std::panic::catch_unwind(|| {
                if dupe_of.is_some() {
                    (Vec::new(), 0)
                } else {
                    (chunk(&body), simhash(&body))
                }
            })
        );
        let (chunks, fingerprint) = match shaped {
            Ok(v) => v,
            Err(_) => {
                tracing::warn!("skipping page {} ({}): chunker panic", page.id, page.title);
                stats.skipped_broken += 1;
                return Ok(true);
            }
        };
        if dupe_of.is_none() && chunks.is_empty() {
            stats.skipped_short += 1;
            return Ok(true);
        }

        let dupe_of = match dupe_of {
            Some(d) => Some(d),
            None if fingerprint != 0 => {
                timed!(timers.catalog, catalog.near_duplicate_of(fingerprint, &id)?)
            }
            None => None,
        };
        if dupe_of.is_some() && chunks.is_empty() {
            stats.skipped_dupe += 1;
        }

        let doc = Doc {
            id,
            uri: canonical_uri.clone(),
            canonical_uri,
            uri_key,
            title: normalize(&page.title),
            lang: if is_bengali(&body) { "bn" } else { "en" }.to_string(),
            simhash: fingerprint,
            content_hash,
            links,
            chunks,
            body,
        };
        let loc = timed!(timers.compress, writer.append(doc.body.as_bytes())?);
        timed!(
            timers.catalog,
            catalog.insert_doc(source_id, &doc, loc, snapshot_at, dupe_of)?
        );
        stats.stored += 1;
        in_batch += 1;

        if in_batch >= BATCH {
            writer.flush()?;
            catalog.set_checkpoint(source_id, &part, last_id)?;
            catalog.commit()?;
            catalog.begin()?;
            in_batch = 0;
            tracing::info!(
                "stored {} documents ({} seen, {:.0} docs/s)",
                stats.stored,
                stats.seen,
                stats.stored as f64 / started.elapsed().as_secs_f64().max(0.001)
            );
        }
        Ok(limit.map(|l| stats.stored < l).unwrap_or(true))
    })?;

    writer.flush()?;
    catalog.set_checkpoint(source_id, &part, last_id)?;
    catalog.commit()?;
    tracing::info!("resolving links");
    let resolved = catalog.resolve_links()?;
    tracing::info!("resolved {resolved} internal links");

    stats.elapsed_s = started.elapsed().as_secs();
    stats.stages = timers.report();
    Ok(stats)
}
