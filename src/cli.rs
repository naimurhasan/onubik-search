use std::path::PathBuf;

use clap::{Parser, Subcommand};

#[derive(Parser)]
#[command(name = "onubik", about = "Bangla + English search engine")]
pub struct Cli {
    #[arg(long, default_value = "data/onubik.noindex", global = true)]
    pub data: PathBuf,

    #[command(subcommand)]
    pub command: Command,
}

#[derive(Subcommand)]
pub enum Command {
    Ingest {
        #[arg(long)]
        dump: PathBuf,
        #[arg(long)]
        limit: Option<u64>,
    },
    Finalize,
    Compact {
        #[arg(long)]
        skip_vacuum: bool,
    },
    Build,
    Search {
        query: Vec<String>,
        #[arg(long, default_value_t = 10)]
        limit: usize,
        #[arg(long)]
        json: bool,
    },
    Serve {
        #[arg(long, default_value = "127.0.0.1:8080")]
        bind: String,
    },
    Export {
        #[arg(long)]
        out: PathBuf,
        #[arg(long)]
        limit: Option<u64>,
        #[arg(long)]
        lang: Option<String>,
    },
    Doctor,
}
