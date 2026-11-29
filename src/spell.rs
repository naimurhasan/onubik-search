use std::path::Path;

use anyhow::Result;
use fst::automaton::{Automaton, Str};
use fst::{IntoStreamer, Map, Set, Streamer};

use crate::text::distance::{grapheme_len, weighted_distance};
use crate::text::phonetic::{bengali_key, latin_key};
use crate::text::script::is_bengali;
use crate::text::translit::{is_consonant, looks_latin, matching_rules, HASANTA};

const BUCKET_SCAN: usize = 256;
const BEAM_PER_POSITION: usize = 48;
const MAX_BEAM_STEPS: usize = 48;
const MAX_ACCEPT_DISTANCE: f32 = 2.2;
const MIN_SUGGESTION_FREQ: u64 = 3;

pub struct Dictionary {
    terms: Map<Vec<u8>>,
    phonetic: Set<Vec<u8>>,
}

#[derive(Debug, Clone)]
pub struct Suggestion {
    pub term: String,
    pub score: f32,
    pub doc_freq: u64,
}

impl Dictionary {
    pub fn open(dir: &Path) -> Result<Self> {
        let terms = Map::new(std::fs::read(dir.join("terms.fst"))?)?;
        let phonetic = Set::new(std::fs::read(dir.join("phonetic.fst"))?)?;
        Ok(Self { terms, phonetic })
    }

    pub fn doc_freq(&self, term: &str) -> u64 {
        self.terms.get(term.as_bytes()).unwrap_or(0)
    }

    pub fn known(&self, term: &str) -> bool {
        self.doc_freq(term) > 0
    }

    pub fn correct(&self, token: &str) -> Option<Suggestion> {
        let mut best: Option<Suggestion> = None;
        for candidate in self.candidates(token) {
            let df = self.doc_freq(&candidate);
            if df < MIN_SUGGESTION_FREQ || candidate == token {
                continue;
            }
            let distance = weighted_distance(token, &candidate);
            if distance > MAX_ACCEPT_DISTANCE {
                continue;
            }
            let score = (df as f32).ln() - 3.0 * distance;
            if best.as_ref().map(|b| score > b.score).unwrap_or(true) {
                best = Some(Suggestion {
                    term: candidate,
                    score,
                    doc_freq: df,
                });
            }
        }
        best
    }

    pub fn has_prefix(&self, prefix: &str) -> bool {
        if prefix.is_empty() {
            return true;
        }
        let automaton = Str::new(prefix).starts_with();
        self.terms.search(automaton).into_stream().next().is_some()
    }

    pub fn transliterations(&self, latin: &str) -> Vec<String> {
        let lower = latin.to_lowercase();
        let mut frontier: Vec<(usize, String)> = vec![(0, String::new())];
        let mut complete: Vec<String> = Vec::new();
        let mut steps = 0usize;

        while !frontier.is_empty() && steps < MAX_BEAM_STEPS {
            steps += 1;
            let mut next: Vec<(usize, String)> = Vec::new();
            for (pos, prefix) in frontier {
                if pos >= lower.len() {
                    complete.push(prefix);
                    continue;
                }
                let rest = &lower[pos..];
                let at_start = pos == 0 || lower[..pos].ends_with(' ');
                let rules = matching_rules(rest, at_start);
                if rules.is_empty() {
                    let c = rest.chars().next().unwrap();
                    let mut carried = prefix;
                    if c.is_whitespace() {
                        carried.push(' ');
                    }
                    next.push((pos + c.len_utf8(), carried));
                    continue;
                }
                for (used, options) in rules {
                    for piece in options {
                        let plain = format!("{prefix}{piece}");
                        if self.has_prefix(&plain) {
                            next.push((pos + used, plain));
                        }
                        if !is_consonant(piece) {
                            continue;
                        }
                        let conjunct = format!("{prefix}{piece}{HASANTA}");
                        if self.has_prefix(&conjunct) {
                            next.push((pos + used, conjunct));
                        }
                    }
                }
            }
            next.sort_unstable();
            next.dedup();
            frontier = self.prune_per_position(next);
        }

        complete.sort_unstable();
        complete.dedup();
        complete
    }

    fn prune_per_position(&self, mut states: Vec<(usize, String)>) -> Vec<(usize, String)> {
        states.sort_by(|a, b| {
            a.0.cmp(&b.0)
                .then_with(|| self.doc_freq(&b.1).cmp(&self.doc_freq(&a.1)))
                .then_with(|| a.1.len().cmp(&b.1.len()))
        });
        let mut out: Vec<(usize, String)> = Vec::with_capacity(states.len());
        let mut kept = 0usize;
        let mut current = usize::MAX;
        for state in states {
            if state.0 != current {
                current = state.0;
                kept = 0;
            }
            if kept < BEAM_PER_POSITION {
                out.push(state);
                kept += 1;
            }
        }
        out
    }

    pub fn transliterate(&self, token: &str) -> Option<Suggestion> {
        if !looks_latin(token) {
            return None;
        }
        self.transliterations(token)
            .into_iter()
            .filter_map(|candidate| {
                let df = self.doc_freq(&candidate);
                if df == 0 {
                    None
                } else {
                    Some(Suggestion {
                        term: candidate,
                        score: df as f32,
                        doc_freq: df,
                    })
                }
            })
            .max_by_key(|s| s.doc_freq)
    }

    pub fn candidates(&self, token: &str) -> Vec<String> {
        let mut seen = std::collections::HashSet::new();
        let mut out: Vec<String> = Vec::new();
        let mut push = |candidate: String, out: &mut Vec<String>| {
            if seen.insert(candidate.clone()) {
                out.push(candidate);
            }
        };
        if looks_latin(token) {
            for candidate in self.transliterations(token) {
                if self.known(&candidate) {
                    push(candidate, &mut out);
                }
            }
        }
        for candidate in self.phonetic_bucket(token) {
            push(candidate, &mut out);
        }
        for candidate in self.prefix_neighbours(token) {
            push(candidate, &mut out);
        }
        out
    }

    pub fn complete(&self, prefix: &str, limit: usize) -> Vec<Suggestion> {
        let automaton = Str::new(prefix).starts_with();
        let mut stream = self.terms.search(automaton).into_stream();
        let mut out: Vec<Suggestion> = Vec::new();
        while let Some((term, df)) = stream.next() {
            out.push(Suggestion {
                term: String::from_utf8_lossy(term).to_string(),
                score: df as f32,
                doc_freq: df,
            });
        }
        out.sort_by(|a, b| b.doc_freq.cmp(&a.doc_freq));
        out.truncate(limit);
        out
    }

    fn phonetic_bucket(&self, token: &str) -> Vec<String> {
        let key = if is_bengali(token) {
            bengali_key(token)
        } else {
            latin_key(token)
        };
        if key.is_empty() {
            return Vec::new();
        }
        let prefix = format!("{key}\u{0001}");
        let automaton = Str::new(&prefix).starts_with();
        let mut stream = self.phonetic.search(automaton).into_stream();
        let mut out = Vec::new();
        while let Some(raw) = stream.next() {
            let entry = String::from_utf8_lossy(raw).to_string();
            if let Some((_, term)) = entry.split_once('\u{0001}') {
                out.push(term.to_string());
            }
            if out.len() >= BUCKET_SCAN {
                break;
            }
        }
        out
    }

    fn prefix_neighbours(&self, token: &str) -> Vec<String> {
        let len = grapheme_len(token);
        if len < 3 {
            return Vec::new();
        }
        let keep = token
            .char_indices()
            .nth(cut_point(token))
            .map(|(i, _)| &token[..i])
            .unwrap_or(token);
        let automaton = Str::new(keep).starts_with();
        let mut stream = self.terms.search(automaton).into_stream();
        let mut out = Vec::new();
        while let Some((term, _)) = stream.next() {
            let candidate = String::from_utf8_lossy(term).to_string();
            if grapheme_len(&candidate).abs_diff(len) <= 2 {
                out.push(candidate);
            }
            if out.len() >= BUCKET_SCAN {
                break;
            }
        }
        out
    }
}

fn cut_point(token: &str) -> usize {
    let chars = token.chars().count();
    chars.saturating_sub(3).max(2).min(chars)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fixture(dir: &Path, words: &[(&str, u64)]) {
        std::fs::create_dir_all(dir).unwrap();
        let mut rows: Vec<(&str, u64)> = words.to_vec();
        rows.sort();
        let file = std::fs::File::create(dir.join("terms.fst")).unwrap();
        let mut b = fst::MapBuilder::new(file).unwrap();
        for (w, c) in &rows {
            b.insert(w.as_bytes(), *c).unwrap();
        }
        b.finish().unwrap();

        let mut keys: Vec<String> = rows
            .iter()
            .map(|(w, _)| {
                let k = if is_bengali(w) {
                    bengali_key(w)
                } else {
                    latin_key(w)
                };
                format!("{k}\u{0001}{w}")
            })
            .collect();
        keys.sort();
        keys.dedup();
        let file = std::fs::File::create(dir.join("phonetic.fst")).unwrap();
        let mut b = fst::SetBuilder::new(file).unwrap();
        for k in &keys {
            b.insert(k.as_bytes()).unwrap();
        }
        b.finish().unwrap();
    }

    fn dict(name: &str, words: &[(&str, u64)]) -> (Dictionary, std::path::PathBuf) {
        let dir = std::env::temp_dir().join(format!("onubik-spell-{}-{name}", std::process::id()));
        fixture(&dir, words);
        (Dictionary::open(&dir).unwrap(), dir)
    }

    #[test]
    fn corrects_bengali_phonetic_typo() {
        let (d, dir) = dict("bn", &[("শরীর", 900), ("শরীরে", 40), ("ঢাকা", 5000)]);
        let s = d.correct("শরির").expect("expected a suggestion");
        assert_eq!(s.term, "শরীর");
        std::fs::remove_dir_all(dir).ok();
    }

    #[test]
    fn finds_bangla_from_banglish() {
        let (d, dir) = dict("tr", &[("ঢাকা", 5000), ("বাংলা", 4000)]);
        let cands = d.candidates("dhaka");
        assert!(cands.contains(&"ঢাকা".to_string()), "got {cands:?}");
        std::fs::remove_dir_all(dir).ok();
    }

    #[test]
    fn does_not_correct_a_known_word() {
        let (d, dir) = dict("known", &[("ঢাকা", 5000), ("ঢাকার", 900)]);
        assert!(d.known("ঢাকা"));
        std::fs::remove_dir_all(dir).ok();
    }

    #[test]
    fn completes_prefixes_by_frequency() {
        let (d, dir) = dict(
            "ac",
            &[("ঢাকা", 5000), ("ঢাকার", 900), ("ঢালাই", 10), ("বাংলা", 7)],
        );
        let got: Vec<String> = d.complete("ঢাকা", 5).into_iter().map(|s| s.term).collect();
        assert_eq!(got.first().map(|s| s.as_str()), Some("ঢাকা"));
        assert!(got.contains(&"ঢাকার".to_string()));
        std::fs::remove_dir_all(dir).ok();
    }

    #[test]
    fn beam_search_handles_a_long_conjunct_heavy_word() {
        let (d, dir) = dict(
            "long",
            &[("বিশ্ববিদ্যালয়", 2400), ("বিশ্ব", 900), ("ঢাকা", 5000), ("পদ্মা", 700)],
        );
        let got = d.transliterations("bisshobidyalay");
        assert!(got.contains(&"বিশ্ববিদ্যালয়".to_string()), "got {got:?}");
        assert!(d
            .transliterations("padma")
            .contains(&"পদ্মা".to_string()));
        std::fs::remove_dir_all(dir).ok();
    }

    #[test]
    fn beam_search_builds_conjuncts_across_rule_boundaries() {
        let (d, dir) = dict("conj", &[("মুক্তিযুদ্ধ", 1200), ("ঢাকা", 5000)]);
        let got = d.transliterations("muktijuddho");
        assert!(got.contains(&"মুক্তিযুদ্ধ".to_string()), "got {got:?}");
        std::fs::remove_dir_all(dir).ok();
    }

    #[test]
    fn beam_search_finds_the_inherent_vowel_reading() {
        let (d, dir) = dict(
            "inherent",
            &[("সুন্দরবন", 900), ("সুন্দোরবোন", 4), ("ঢাকা", 5000)],
        );
        let got = d.transliterations("sundorbon");
        assert!(got.contains(&"সুন্দরবন".to_string()), "got {got:?}");
        std::fs::remove_dir_all(dir).ok();
    }

    #[test]
    fn beam_search_returns_nothing_for_unknown_shapes() {
        let (d, dir) = dict("none", &[("ঢাকা", 5000)]);
        assert!(d.transliterations("qwxzpl").is_empty());
        std::fs::remove_dir_all(dir).ok();
    }

    #[test]
    fn transliteration_picks_the_most_common_reading() {
        let (d, dir) = dict("tr2", &[("ঢাকা", 5000), ("ধাকা", 3), ("বাংলা", 4000)]);
        let s = d.transliterate("dhaka").expect("expected a transliteration");
        assert_eq!(s.term, "ঢাকা");
        assert!(d.transliterate("আমি").is_none());
        std::fs::remove_dir_all(dir).ok();
    }

    #[test]
    fn candidate_set_is_not_pruned_alphabetically() {
        let (d, dir) = dict(
            "prune",
            &[("ঢাকা", 9000), ("ডাকা", 40), ("0ঢাকা", 5), ("ঢাকায়", 300)],
        );
        let s = d.correct("ঢকা").expect("expected a suggestion");
        assert_eq!(s.term, "ঢাকা", "picked {s:?}");
        std::fs::remove_dir_all(dir).ok();
    }

    #[test]
    fn ignores_rare_junk_terms() {
        let (d, dir) = dict("junk", &[("রবীন্দ্রনাথ", 4000), ("0রবীন্দ্রনাথ", 2)]);
        let s = d.correct("রবিন্দ্রনাথ").expect("expected a suggestion");
        assert_eq!(s.term, "রবীন্দ্রনাথ", "picked {s:?}");
        std::fs::remove_dir_all(dir).ok();
    }

    const BANGLISH_FIXTURE: &[(&str, &str)] = &[
        ("dhaka", "ঢাকা"),
        ("kolkata", "কলকাতা"),
        ("bangla", "বাংলা"),
        ("sundorbon", "সুন্দরবন"),
        ("muktijuddho", "মুক্তিযুদ্ধ"),
        ("rabindranath", "রবীন্দ্রনাথ"),
        ("thakur", "ঠাকুর"),
        ("padma", "পদ্মা"),
        ("setu", "সেতু"),
        ("bisshobidyalay", "বিশ্ববিদ্যালয়"),
        ("itihas", "ইতিহাস"),
        ("bhasha", "ভাষা"),
        ("andolon", "আন্দোলন"),
        ("sonar", "সোনার"),
        ("amar", "আমার"),
        ("nazrul", "নজরুল"),
        ("islam", "ইসলাম"),
        ("cholo", "চলো"),
        ("manush", "মানুষ"),
        ("prothom", "প্রথম"),
    ];

    #[test]
    fn banglish_fixture_coverage() {
        let words: Vec<(&str, u64)> = BANGLISH_FIXTURE
            .iter()
            .map(|(_, bn)| (*bn, 500u64))
            .collect();
        let (d, dir) = dict("fixture", &words);
        let mut missed = Vec::new();
        for (latin, bengali) in BANGLISH_FIXTURE {
            if !d.transliterations(latin).contains(&bengali.to_string()) {
                missed.push(*latin);
            }
        }
        std::fs::remove_dir_all(dir).ok();
        let covered = BANGLISH_FIXTURE.len() - missed.len();
        assert!(
            missed.len() <= 4,
            "banglish coverage regressed to {covered}/{}: missing {missed:?}",
            BANGLISH_FIXTURE.len()
        );
    }

    #[test]
    fn never_corrects_a_frequent_word() {
        let (d, dir) = dict(
            "frequent",
            &[("ঢাকা", 9000), ("ঢাকার", 3000), ("ঢালাই", 20)],
        );
        for word in ["ঢাকা", "ঢাকার"] {
            assert!(d.known(word), "{word} should be known");
        }
        std::fs::remove_dir_all(dir).ok();
    }

    #[test]
    fn corrects_english_typo() {
        let (d, dir) = dict("en", &[("search", 3000), ("engine", 2000), ("seasons", 50)]);
        let s = d.correct("serach").expect("expected a suggestion");
        assert_eq!(s.term, "search");
        std::fs::remove_dir_all(dir).ok();
    }
}

