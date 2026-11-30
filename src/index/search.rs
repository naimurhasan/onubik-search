use std::collections::HashMap;
use std::time::Instant;

use anyhow::Result;
use tantivy::collector::TopDocs;
use tantivy::query::{BooleanQuery, BoostQuery, Occur, PhraseQuery, Query, TermQuery};
use tantivy::schema::{Field, IndexRecordOption, Value};
use tantivy::{IndexReader, TantivyDocument, Term};

use crate::config::Paths;
use crate::index::builder::open_current;
use crate::index::schema::Fields;
use crate::query::{parse, ParsedQuery, Unit};
use crate::spell::Dictionary;
use crate::text::translit::looks_latin;
use crate::store::catalog::Catalog;
use crate::store::pack::PackReader;
use crate::types::{doc_id_hex, Correction, Hit, Results};

const CANDIDATES: usize = 300;
const SNIPPET_CHARS: usize = 220;
const RANK_STATIC: f32 = 0.22;
const RANK_EARLY_CHUNK: f32 = 0.06;
const STATIC_REFERENCE: f32 = 9.0;
const AUTOCORRECT_FREQ_RATIO: f32 = 20.0;
const TRANSLITERATE_FREQ_RATIO: u64 = 10;
const RANK_TITLE_EXACT: f32 = 0.45;
const RERANK_POOL: usize = 3;

struct Candidate {
    chunk_id: i64,
    doc_id64: u64,
    chunk_ord: u64,
    static_rank: f32,
    bm25: f32,
}

pub struct Engine {
    paths: Paths,
    reader: IndexReader,
    fields: Fields,
    dictionary: Option<Dictionary>,
    packs: PackReader,
    pub generation: u32,
}

impl Engine {
    pub fn chunk_count(&self) -> u64 {
        self.reader.searcher().num_docs()
    }

    pub fn open(paths: &Paths) -> Result<Self> {
        let (index, fields, generation) = open_current(paths)?;
        let reader = index.reader()?;
        let dictionary = Dictionary::open(&paths.fst(generation)).ok();
        Ok(Self {
            paths: paths.clone(),
            reader,
            fields,
            dictionary,
            packs: PackReader::new(paths),
            generation,
        })
    }

    pub fn catalog(&self) -> Result<Catalog> {
        Catalog::open_readonly(&self.paths)
    }

    pub fn complete(&self, prefix: &str, limit: usize) -> Vec<String> {
        let prefix = crate::text::normalize::fold_token(prefix.trim());
        match (&self.dictionary, prefix.is_empty()) {
            (Some(d), false) => d.complete(&prefix, limit).into_iter().map(|s| s.term).collect(),
            _ => Vec::new(),
        }
    }

    pub fn search(&self, raw: &str, limit: usize) -> Result<Results> {
        let started = Instant::now();
        let mut stages: Vec<(String, u64)> = Vec::new();

        let t = Instant::now();
        let parsed = parse(raw);
        stages.push(("parse".into(), t.elapsed().as_micros() as u64));

        if parsed.is_empty() {
            return Ok(Results {
                query: raw.to_string(),
                effective_query: raw.to_string(),
                correction: Correction::None,
                hits: Vec::new(),
                took_ms: 0,
                stage_us: stages,
            });
        }

        let t = Instant::now();
        let (effective, correction) = self.apply_correction(raw, &parsed)?;
        stages.push(("correct".into(), t.elapsed().as_micros() as u64));

        let active = match &correction {
            Correction::AutoCorrected { applied, .. } => parse(applied),
            _ => parsed,
        };
        let t = Instant::now();
        let mut candidates = self.retrieve(&active)?;
        let mut correction = correction;
        let mut effective = effective;
        let mut active = active;
        if candidates.is_empty() {
            if let Some(partial) = self.fallback_transliteration(&active) {
                let retry = parse(&partial);
                let found = self.retrieve(&retry)?;
                if !found.is_empty() {
                    candidates = found;
                    active = retry;
                    effective = partial.clone();
                    correction = Correction::AutoCorrected {
                        applied: partial,
                        original: raw.to_string(),
                    };
                }
            }
        }
        stages.push(("retrieve".into(), t.elapsed().as_micros() as u64));

        let t = Instant::now();
        let collapsed = collapse(candidates);
        stages.push(("collapse".into(), t.elapsed().as_micros() as u64));

        let t = Instant::now();
        let pool = rerank(collapsed, limit * RERANK_POOL);
        let ranked = self.promote_exact_titles(pool, &active, limit)?;
        stages.push(("rerank".into(), t.elapsed().as_micros() as u64));

        let t = Instant::now();
        let hits = self.present(&ranked, &active, &mut stages)?;
        stages.push(("snippet".into(), t.elapsed().as_micros() as u64));

        Ok(Results {
            query: raw.to_string(),
            effective_query: effective,
            correction,
            hits,
            took_ms: started.elapsed().as_millis() as u64,
            stage_us: stages,
        })
    }

    fn apply_correction(&self, raw: &str, parsed: &ParsedQuery) -> Result<(String, Correction)> {
        let dictionary = match &self.dictionary {
            Some(d) => d,
            None => return Ok((raw.to_string(), Correction::None)),
        };
        let units = parsed.all_units();
        if units.is_empty() {
            return Ok((raw.to_string(), Correction::None));
        }
        let mut replacements: HashMap<String, (String, u64, u64)> = HashMap::new();

        if let Some(all) = self.transliterate_whole_query(dictionary, &units) {
            replacements = all;
        } else {
            for unit in &units {
                let own = dictionary
                    .doc_freq(&unit.plain)
                    .max(dictionary.doc_freq(&unit.stem));
                if own > 2 {
                    continue;
                }
                if let Some(s) = dictionary.correct(&unit.plain) {
                    replacements.insert(unit.plain.clone(), (s.term, s.doc_freq, own));
                }
            }
        }
        if replacements.is_empty() {
            return Ok((raw.to_string(), Correction::None));
        }
        let rewritten = rewrite(raw, &replacements);
        let total_own: u64 = replacements.values().map(|(_, _, own)| *own).sum();
        let total_new: u64 = replacements.values().map(|(_, df, _)| *df).sum();
        let confident = total_own == 0
            || total_new as f32 > AUTOCORRECT_FREQ_RATIO * (total_own.max(1) as f32);
        if confident {
            Ok((
                rewritten.clone(),
                Correction::AutoCorrected {
                    applied: rewritten,
                    original: raw.to_string(),
                },
            ))
        } else {
            Ok((
                raw.to_string(),
                Correction::DidYouMean {
                    suggestion: rewritten,
                },
            ))
        }
    }

    fn fallback_transliteration(&self, q: &ParsedQuery) -> Option<String> {
        let dictionary = self.dictionary.as_ref()?;
        let units = q.all_units();
        if units.is_empty() || !units.iter().all(|u| looks_latin(&u.plain)) {
            return None;
        }
        let kept: Vec<String> = units
            .iter()
            .filter_map(|u| dictionary.transliterate(&u.plain).map(|s| s.term))
            .collect();
        if kept.is_empty() {
            return None;
        }
        Some(kept.join(" "))
    }

    fn transliterate_whole_query(
        &self,
        dictionary: &Dictionary,
        units: &[&Unit],
    ) -> Option<HashMap<String, (String, u64, u64)>> {
        if units.is_empty() || !units.iter().all(|u| looks_latin(&u.plain)) {
            return None;
        }
        let mut out = HashMap::new();
        let mut gained = 0u64;
        let mut had = 0u64;
        for unit in units {
            let own = dictionary.doc_freq(&unit.plain);
            let best = dictionary.transliterate(&unit.plain)?;
            gained += best.doc_freq;
            had += own;
            out.insert(unit.plain.clone(), (best.term, best.doc_freq, own));
        }
        if gained > had.max(1) * TRANSLITERATE_FREQ_RATIO {
            Some(out)
        } else {
            None
        }
    }

    fn retrieve(&self, q: &ParsedQuery) -> Result<Vec<Candidate>> {
        let searcher = self.reader.searcher();
        let query = self.build_query(q);
        let found = searcher.search(&query, &TopDocs::with_limit(CANDIDATES).order_by_score())?;
        let mut out = Vec::with_capacity(found.len());
        for (score, address) in found {
            let doc: TantivyDocument = searcher.doc(address)?;
            let chunk_id = first_u64(&doc, self.fields.chunk_id).unwrap_or(0) as i64;
            out.push(Candidate {
                chunk_id,
                doc_id64: first_u64(&doc, self.fields.doc_id64).unwrap_or(0),
                chunk_ord: first_u64(&doc, self.fields.chunk_ord).unwrap_or(0),
                static_rank: first_f64(&doc, self.fields.static_rank).unwrap_or(0.0) as f32,
                bm25: score,
            });
        }
        Ok(out)
    }

    fn build_query(&self, q: &ParsedQuery) -> Box<dyn Query> {
        let f = &self.fields;
        let weighted: [(Field, f32, bool); 5] = [
            (f.title, 4.0, true),
            (f.title_exact, 6.0, false),
            (f.headings, 2.0, true),
            (f.anchor_in, 3.0, true),
            (f.body, 1.0, true),
        ];
        let mut clauses: Vec<(Occur, Box<dyn Query>)> = Vec::new();

        for unit in &q.units {
            let mut per_field: Vec<(Occur, Box<dyn Query>)> = Vec::new();
            for (field, boost, stemmed) in weighted {
                let value = if stemmed { &unit.stem } else { &unit.plain };
                let term = Term::from_field_text(field, value);
                let tq = TermQuery::new(term, IndexRecordOption::WithFreqs);
                per_field.push((
                    Occur::Should,
                    Box::new(BoostQuery::new(Box::new(tq), boost)),
                ));
            }
            clauses.push((Occur::Must, Box::new(BooleanQuery::new(per_field))));
        }

        for phrase in &q.phrases {
            let mut per_field: Vec<(Occur, Box<dyn Query>)> = Vec::new();
            for (field, boost, stemmed) in weighted {
                let terms: Vec<Term> = phrase
                    .iter()
                    .map(|u| {
                        Term::from_field_text(field, if stemmed { &u.stem } else { &u.plain })
                    })
                    .collect();
                if terms.len() < 2 {
                    continue;
                }
                let pq = PhraseQuery::new(terms);
                per_field.push((
                    Occur::Should,
                    Box::new(BoostQuery::new(Box::new(pq), boost * 2.0)),
                ));
            }
            if !per_field.is_empty() {
                clauses.push((Occur::Must, Box::new(BooleanQuery::new(per_field))));
            }
        }

        for unit in &q.excluded {
            let term = Term::from_field_text(f.body, &unit.stem);
            clauses.push((
                Occur::MustNot,
                Box::new(TermQuery::new(term, IndexRecordOption::Basic)),
            ));
        }

        if let Some(lang) = &q.lang {
            let term = Term::from_field_text(f.lang, lang);
            clauses.push((
                Occur::Must,
                Box::new(TermQuery::new(term, IndexRecordOption::Basic)),
            ));
        }

        Box::new(BooleanQuery::new(clauses))
    }

    fn promote_exact_titles(
        &self,
        mut pool: Vec<Candidate>,
        q: &ParsedQuery,
        limit: usize,
    ) -> Result<Vec<Candidate>> {
        let catalog = self.catalog()?;
        let wanted: Vec<String> = q.all_units().iter().map(|u| u.plain.clone()).collect();
        if wanted.is_empty() {
            pool.truncate(limit);
            return Ok(pool);
        }
        for c in pool.iter_mut() {
            let Some((_, doc)) = catalog.chunk(c.chunk_id)? else {
                continue;
            };
            let title_terms = crate::text::segment::terms(&doc.title, false);
            if title_terms == wanted {
                c.bm25 *= 1.0 + RANK_TITLE_EXACT;
            }
        }
        pool.sort_by(|a, b| b.bm25.total_cmp(&a.bm25));
        pool.truncate(limit);
        Ok(pool)
    }

    fn present(
        &self,
        ranked: &[Candidate],
        q: &ParsedQuery,
        stages: &mut Vec<(String, u64)>,
    ) -> Result<Vec<Hit>> {
        let t_open = Instant::now();
        let catalog = self.catalog()?;
        let open_us = t_open.elapsed().as_micros() as u64;
        let mut lookup_us = 0u64;
        let mut unpack_us = 0u64;
        let mut build_us = 0u64;
        let wanted = crate::highlight::wanted_from(
            q.all_units().iter().map(|u| u.stem.clone()).collect::<Vec<_>>(),
        );
        let mut out = Vec::with_capacity(ranked.len());
        for c in ranked {
            let t = Instant::now();
            let row = catalog.chunk(c.chunk_id)?;
            lookup_us += t.elapsed().as_micros() as u64;
            let Some((chunk, doc)) = row else {
                continue;
            };
            let t = Instant::now();
            let body = self.packs.read(doc.location);
            unpack_us += t.elapsed().as_micros() as u64;
            let t = Instant::now();
            let snippet = match body {
                Ok(body) => match body.get(chunk.start_byte..chunk.end_byte) {
                    Some(text) => crate::highlight::snippet(text, &wanted, SNIPPET_CHARS),
                    None => String::new(),
                },
                Err(_) => String::new(),
            };
            build_us += t.elapsed().as_micros() as u64;
            out.push(Hit {
                doc_id: doc_id_hex(&doc.doc_id),
                title: doc.title,
                canonical_uri: doc.canonical_uri,
                heading_path: chunk.heading_path,
                chunk_ord: chunk.ord,
                snippet,
                score: c.bm25,
                lang: chunk.lang,
            });
        }
        stages.push(("  sql_open".into(), open_us));
        stages.push(("  sql_rows".into(), lookup_us));
        stages.push(("  unpack".into(), unpack_us));
        stages.push(("  highlight".into(), build_us));
        Ok(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn quality_multiplier_is_scale_free_and_bounded() {
        let weak = quality_multiplier(1.1, 4);
        let strong = quality_multiplier(6.2, 0);
        assert!(strong > weak);
        assert!(weak >= 1.0 && strong <= 1.0 + RANK_STATIC + RANK_EARLY_CHUNK);
    }

    #[test]
    fn a_well_linked_page_overtakes_a_slightly_better_match() {
        let obscure = 191.0 * quality_multiplier(1.1, 1);
        let famous = 184.0 * quality_multiplier(6.2, 1);
        assert!(
            famous > obscure,
            "famous {famous} did not overtake obscure {obscure}"
        );
    }

    #[test]
    fn quality_cannot_overturn_a_large_relevance_gap() {
        let relevant = 300.0 * quality_multiplier(0.0, 8);
        let popular = 180.0 * quality_multiplier(9.0, 0);
        assert!(relevant > popular);
    }

    #[test]
    fn clamps_static_rank_above_the_reference() {
        assert_eq!(
            quality_multiplier(100.0, 0),
            quality_multiplier(STATIC_REFERENCE, 0)
        );
    }
}

fn collapse(candidates: Vec<Candidate>) -> Vec<Candidate> {
    let mut best: HashMap<u64, Candidate> = HashMap::new();
    for c in candidates {
        match best.get(&c.doc_id64) {
            Some(existing) if existing.bm25 >= c.bm25 => {}
            _ => {
                best.insert(c.doc_id64, c);
            }
        }
    }
    best.into_values().collect()
}

fn quality_multiplier(static_rank: f32, chunk_ord: u64) -> f32 {
    let quality = (static_rank / STATIC_REFERENCE).clamp(0.0, 1.0);
    let early = 1.0 / (1.0 + chunk_ord as f32);
    1.0 + RANK_STATIC * quality + RANK_EARLY_CHUNK * early
}

fn rerank(mut candidates: Vec<Candidate>, limit: usize) -> Vec<Candidate> {
    for c in candidates.iter_mut() {
        c.bm25 *= quality_multiplier(c.static_rank, c.chunk_ord);
    }
    candidates.sort_by(|a, b| b.bm25.total_cmp(&a.bm25));
    candidates.truncate(limit);
    candidates
}

fn rewrite(raw: &str, replacements: &HashMap<String, (String, u64, u64)>) -> String {
    raw.split_whitespace()
        .map(|word| {
            let key = crate::text::normalize::fold_token(
                word.trim_matches(|c: char| !c.is_alphanumeric()),
            );
            match replacements.get(&key) {
                Some((with, _, _)) => with.clone(),
                None => word.to_string(),
            }
        })
        .collect::<Vec<_>>()
        .join(" ")
}

fn first_u64(doc: &TantivyDocument, field: Field) -> Option<u64> {
    doc.get_first(field)?.as_u64()
}

fn first_f64(doc: &TantivyDocument, field: Field) -> Option<f64> {
    doc.get_first(field)?.as_f64()
}
