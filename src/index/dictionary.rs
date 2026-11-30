use std::collections::BTreeSet;
use std::io::{BufRead, BufReader, BufWriter, Write};
use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use tantivy::schema::Field;
use tantivy::termdict::{TermMerger, TermStreamer};
use tantivy::Index;

use crate::index::dictionary;
use crate::text::phonetic::{bengali_key, latin_key};
use crate::text::script::{is_bengali, token_script, Script};

const BUCKETS: usize = 256;
const SEPARATOR: char = '\u{0001}';

pub fn write(index: &Index, fields: &[Field], dir: &Path, min_df: u64) -> Result<usize> {
    let searcher = index.reader()?.searcher();
    let readers: Vec<_> = searcher
        .segment_readers()
        .iter()
        .flat_map(|seg| fields.iter().map(move |f| seg.inverted_index(*f)))
        .collect::<tantivy::Result<Vec<_>>>()?;

    let streams: Vec<TermStreamer> = readers
        .iter()
        .map(|r| r.terms().stream())
        .collect::<std::io::Result<Vec<_>>>()?;

    let mut spill = Spill::open(dir)?;
    let terms_file = BufWriter::new(std::fs::File::create(dir.join("terms.fst"))?);
    let mut builder = fst::MapBuilder::new(terms_file).context("terms fst")?;

    let mut merger = TermMerger::new(streams);
    let mut kept = 0usize;
    while merger.advance() {
        let df: u64 = merger
            .current_segment_ords_and_term_infos()
            .map(|(_, info)| info.doc_freq as u64)
            .sum();
        if df < min_df {
            continue;
        }
        let term = match std::str::from_utf8(merger.key()) {
            Ok(t) if t.chars().count() >= 2 => t,
            _ => continue,
        };
        builder.insert(term.as_bytes(), df)?;
        kept += 1;
        if let Some(key) = phonetic_key(term) {
            spill.push(&key, term)?;
        }
    }
    builder.finish()?;

    spill.finish(&dir.join("phonetic.fst"))?;
    Ok(kept)
}

fn phonetic_key(term: &str) -> Option<String> {
    let key = if is_bengali(term) {
        bengali_key(term)
    } else if token_script(term) == Script::Latin {
        latin_key(term)
    } else {
        String::new()
    };
    if key.is_empty() {
        None
    } else {
        Some(key)
    }
}

fn bucket_of(key: &str) -> usize {
    key.as_bytes().first().copied().unwrap_or(0) as usize
}

struct Spill {
    dir: PathBuf,
    files: Vec<Option<BufWriter<std::fs::File>>>,
}

impl Spill {
    fn open(dir: &Path) -> Result<Self> {
        let dir = dir.join("phonetic-buckets");
        std::fs::remove_dir_all(&dir).ok();
        std::fs::create_dir_all(&dir)?;
        Ok(Self {
            dir,
            files: (0..BUCKETS).map(|_| None).collect(),
        })
    }

    fn push(&mut self, key: &str, term: &str) -> Result<()> {
        let b = bucket_of(key);
        if self.files[b].is_none() {
            let path = self.dir.join(format!("{b:03}"));
            self.files[b] = Some(BufWriter::new(std::fs::File::create(path)?));
        }
        let f = self.files[b].as_mut().expect("bucket just opened");
        writeln!(f, "{key}{SEPARATOR}{term}")?;
        Ok(())
    }

    fn finish(mut self, out: &Path) -> Result<()> {
        for f in self.files.iter_mut().flatten() {
            f.flush()?;
        }
        self.files.clear();

        let file = BufWriter::new(std::fs::File::create(out)?);
        let mut builder = fst::SetBuilder::new(file).context("phonetic fst")?;
        for b in 0..BUCKETS {
            let path = self.dir.join(format!("{b:03}"));
            if !path.exists() {
                continue;
            }
            let sorted: BTreeSet<String> = BufReader::new(std::fs::File::open(&path)?)
                .lines()
                .collect::<std::io::Result<_>>()?;
            for line in sorted {
                builder.insert(line.as_bytes())?;
            }
        }
        builder.finish()?;
        std::fs::remove_dir_all(&self.dir).ok();
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tantivy::doc;

    fn scratch(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("onubik-dict-{}-{name}", std::process::id()));
        std::fs::remove_dir_all(&dir).ok();
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn indexed(dir: &Path, bodies: &[&str]) -> Index {
        std::fs::create_dir_all(dir).unwrap();
        let (schema_def, f) = crate::index::schema::build();
        let index = Index::create_in_dir(dir, schema_def).unwrap();
        crate::index::schema::register_tokenizers(&index);
        let mut writer = index.writer_with_num_threads(1, 50_000_000).unwrap();
        for (i, body) in bodies.iter().enumerate() {
            writer
                .add_document(doc!(
                    f.chunk_id => i as u64,
                    f.doc_id64 => i as u64,
                    f.chunk_ord => 0u64,
                    f.static_rank => 0.0f64,
                    f.title => "",
                    f.title_exact => "",
                    f.headings => "",
                    f.body => *body,
                    f.anchor_in => "",
                    f.lang => "en",
                ))
                .unwrap();
        }
        writer.commit().unwrap();
        writer.wait_merging_threads().unwrap();
        index
    }

    #[test]
    fn document_frequency_comes_from_the_index_and_honours_the_floor() {
        let root = scratch("df");
        let index = indexed(&root.join("idx"), &["dhaka city", "dhaka river", "lonely"]);
        let f = crate::index::schema::fields_of(&index.schema()).unwrap();
        let out = root.join("fst");
        std::fs::create_dir_all(&out).unwrap();

        let kept = dictionary::write(&index, &[f.body], &out, 2).unwrap();
        let map = fst::Map::new(std::fs::read(out.join("terms.fst")).unwrap()).unwrap();
        assert_eq!(map.get("dhaka"), Some(2));
        assert_eq!(map.get("citi").or(map.get("city")), None);
        assert_eq!(map.get("lone").or(map.get("lonely")), None);
        assert_eq!(kept, map.len());
    }

    #[test]
    fn phonetic_keys_are_written_in_sorted_order_across_buckets() {
        let root = scratch("phon");
        let index = indexed(
            &root.join("idx"),
            &["zebra apple apple", "zebra apple mango", "mango zebra"],
        );
        let f = crate::index::schema::fields_of(&index.schema()).unwrap();
        let out = root.join("fst");
        std::fs::create_dir_all(&out).unwrap();
        dictionary::write(&index, &[f.body], &out, 2).unwrap();

        let set = fst::Set::new(std::fs::read(out.join("phonetic.fst")).unwrap()).unwrap();
        let mut stream = set.stream();
        let mut rows: Vec<String> = Vec::new();
        while let Some(k) = fst::Streamer::next(&mut stream) {
            rows.push(String::from_utf8(k.to_vec()).unwrap());
        }
        assert!(!rows.is_empty());
        let mut sorted = rows.clone();
        sorted.sort();
        assert_eq!(rows, sorted);
        assert!(rows.iter().all(|r| r.contains(SEPARATOR)));
        assert!(!out.join("phonetic-buckets").exists());
    }
}
