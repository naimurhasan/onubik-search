mod api;
mod chunker;
mod cli;
mod config;
mod export;
mod highlight;
mod index;
mod ingest;
mod query;
mod simhash;
mod spell;
mod store;
mod text;
mod types;
mod wikitext;

use anyhow::Result;
use clap::Parser;

use crate::cli::{Cli, Command};
use crate::config::Paths;

fn main() -> Result<()> {
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| "onubik=info".into()),
        )
        .with_target(false)
        .init();

    let cli = Cli::parse();
    let paths = Paths::new(&cli.data);

    match cli.command {
        Command::Ingest { dump, limit } => {
            let stats = ingest::wikipedia_dump(&paths, &dump, limit)?;
            println!(
                "ingested {} documents in {}s ({} seen, {} too short, {} duplicates, {} unparseable)",
                stats.stored, stats.elapsed_s, stats.seen, stats.skipped_short, stats.skipped_dupe,
                stats.skipped_broken
            );
            let total: u64 = stats.stages.iter().map(|(_, ms)| *ms).sum();
            for (name, ms) in &stats.stages {
                println!("  {name:<10} {:>8.2} s", *ms as f64 / 1_000_000.0);
            }
            println!("  {:<10} {:>8.2} s accounted, rest is XML + I/O", "total", total as f64 / 1_000_000.0);
        }
        Command::Finalize => {
            let catalog = store::catalog::Catalog::open(&paths)?;
            catalog.tune_for_bulk()?;
            tracing::info!("building indexes");
            catalog.build_indexes()?;
            tracing::info!("resolving links");
            let resolved = catalog.resolve_links()?;
            println!("finalised catalog · {resolved} internal links resolved");
        }
        Command::Compact { skip_vacuum } => {
            let catalog = store::catalog::Catalog::open(&paths)?;
            let before = std::fs::metadata(paths.catalog())?.len();
            tracing::info!("compacting the link table");
            let c = catalog.compact_links()?;
            if !skip_vacuum {
                tracing::info!("vacuuming");
                catalog.vacuum()?;
            }
            let after = std::fs::metadata(paths.catalog())?.len();
            println!(
                "compacted links · {} rows -> {} resolved · catalog {:.1} GB -> {:.1} GB",
                c.before,
                c.kept,
                before as f64 / 1_073_741_824.0,
                after as f64 / 1_073_741_824.0
            );
        }
        Command::Build => {
            let stats = index::builder::build(&paths)?;
            println!(
                "built generation {} · {} documents · {} chunks · {} dictionary terms · index {:.1} MB",
                stats.gen,
                stats.docs,
                stats.chunks,
                stats.terms,
                stats.index_bytes as f64 / 1_048_576.0
            );
        }
        Command::Search { query, limit, json } => {
            let engine = index::search::Engine::open(&paths)?;
            let results = engine.search(&query.join(" "), limit)?;
            if json {
                println!("{}", serde_json::to_string_pretty(&results)?);
            } else {
                print_results(&results);
            }
        }
        Command::Serve { bind } => serve(&paths, &bind)?,
        Command::Export { out, limit, lang } => {
            let stats = export::jsonl(&paths, &out, limit, lang.as_deref())?;
            println!(
                "exported {} documents · {:.2} GB · {}",
                stats.written,
                stats.bytes as f64 / 1_073_741_824.0,
                out.display()
            );
        }
        Command::Doctor => doctor(&paths)?,
    }
    Ok(())
}

fn print_results(r: &types::Results) {
    match &r.correction {
        types::Correction::AutoCorrected { applied, original } => {
            println!("Showing results for \"{applied}\" (instead of \"{original}\")\n");
        }
        types::Correction::DidYouMean { suggestion } => {
            println!("Did you mean \"{suggestion}\"?\n");
        }
        types::Correction::None => {}
    }
    for (i, hit) in r.hits.iter().enumerate() {
        println!("{:>2}. {}  [{:.2}]", i + 1, hit.title, hit.score);
        println!("    {}", hit.canonical_uri);
        if !hit.heading_path.is_empty() {
            println!("    § {}", hit.heading_path);
        }
        println!("    {}", strip_tags(&hit.snippet));
        println!();
    }
    let stages: Vec<String> = r
        .stage_us
        .iter()
        .map(|(n, us)| format!("{n} {:.1}ms", *us as f64 / 1000.0))
        .collect();
    println!(
        "{} results in {} ms ({})",
        r.hits.len(),
        r.took_ms,
        stages.join(", ")
    );
}

fn strip_tags(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut depth = 0usize;
    for c in s.chars() {
        match c {
            '<' => depth += 1,
            '>' => depth = depth.saturating_sub(1),
            _ if depth == 0 => out.push(c),
            _ => {}
        }
    }
    out.replace("&amp;", "&")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&#39;", "'")
}

fn serve(paths: &Paths, bind: &str) -> Result<()> {
    let runtime = tokio::runtime::Runtime::new()?;
    runtime.block_on(async {
        let app = api::router(paths)?;
        let listener = tokio::net::TcpListener::bind(bind).await?;
        println!("onubik serving on http://{bind}");
        axum::serve(listener, app)
            .with_graceful_shutdown(async {
                let _ = tokio::signal::ctrl_c().await;
            })
            .await?;
        Ok::<(), anyhow::Error>(())
    })
}

fn doctor(paths: &Paths) -> Result<()> {
    println!("data root      {}", paths.root.display());
    println!(
        "spotlight      {}",
        if paths.root.to_string_lossy().contains(".noindex") {
            "excluded (.noindex suffix)"
        } else {
            "NOT excluded — rename the data directory to end in .noindex"
        }
    );
    match paths.read_current() {
        Some(gen) => {
            println!("generation     gen-{gen:06}");
            println!("index         {}", paths.generation(gen).display());
            println!(
                "dictionaries  {}",
                if paths.fst(gen).join("terms.fst").exists() {
                    "present"
                } else {
                    "missing"
                }
            );
        }
        None => println!("generation     none — run `onubik build`"),
    }
    if let Ok(catalog) = store::catalog::Catalog::open(paths) {
        println!("documents      {}", catalog.doc_count()?);
        println!("chunks         {}", catalog.chunk_count()?);
    }
    let packs = dir_bytes(&paths.packs());
    println!("packs          {:.1} MB", packs as f64 / 1_048_576.0);
    Ok(())
}

fn dir_bytes(dir: &std::path::Path) -> u64 {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return 0;
    };
    entries
        .filter_map(|e| e.ok())
        .filter_map(|e| e.metadata().ok())
        .map(|m| if m.is_dir() { 0 } else { m.len() })
        .sum()
}
