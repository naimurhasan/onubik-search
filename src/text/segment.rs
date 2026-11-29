use unicode_segmentation::UnicodeSegmentation;

use crate::text::normalize::fold_token;
use crate::text::script::{token_script, Script};
use crate::text::stem::{stem_bengali, stem_english};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Tok {
    pub term: String,
    pub start: usize,
    pub end: usize,
}

pub fn spans(text: &str) -> Vec<(usize, usize)> {
    text.split_word_bound_indices()
        .filter_map(|(start, raw)| {
            let trimmed = trim_marks(raw);
            if trimmed.is_empty() {
                return None;
            }
            let offset = raw.find(trimmed).unwrap_or(0);
            Some((start + offset, start + offset + trimmed.len()))
        })
        .collect()
}

pub fn count_words(text: &str) -> usize {
    text.split_word_bound_indices()
        .filter(|(_, raw)| !trim_marks(raw).is_empty())
        .count()
}

pub fn segment(text: &str) -> Vec<Tok> {
    spans(text)
        .into_iter()
        .map(|(start, end)| Tok {
            term: text[start..end].to_string(),
            start,
            end,
        })
        .collect()
}

pub fn analyze(text: &str, stemming: bool) -> Vec<Tok> {
    segment(text)
        .into_iter()
        .filter_map(|mut t| {
            t.term = fold_token(&t.term);
            if t.term.is_empty() {
                return None;
            }
            if stemming {
                t.term = stem_token(&t.term);
            }
            Some(t)
        })
        .collect()
}

pub fn stem_token(token: &str) -> String {
    match token_script(token) {
        Script::Bengali => stem_bengali(token),
        Script::Latin => stem_english(token),
        _ => token.to_string(),
    }
}

pub fn terms(text: &str, stemming: bool) -> Vec<String> {
    analyze(text, stemming).into_iter().map(|t| t.term).collect()
}

fn trim_marks(raw: &str) -> &str {
    raw.trim_matches(|c: char| !c.is_alphanumeric() && c != '\u{09bc}' && c != '\u{09cd}')
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mixed_script_in_one_pass() {
        let t = terms("ঢাকায় COVID-19 ছিল", false);
        assert!(t.contains(&"ঢাকায়".to_string()));
        assert!(t.contains(&"covid".to_string()));
        assert!(t.contains(&"19".to_string()));
    }

    #[test]
    fn offsets_slice_back_to_input() {
        let text = "আমি Dhaka ২০২৪ থাকি";
        for tok in segment(text) {
            assert_eq!(&text[tok.start..tok.end], tok.term);
        }
    }

    #[test]
    fn analyzed_offsets_still_valid_against_input() {
        let text = "আমি Dhaka ২০২৪ থাকি";
        for tok in analyze(text, true) {
            assert!(text.get(tok.start..tok.end).is_some());
        }
    }

    #[test]
    fn folds_digits_and_case_at_token_level() {
        assert_eq!(terms("Dhaka ২০২৪", false), vec!["dhaka", "2024"]);
    }

    #[test]
    fn count_words_matches_segment_length() {
        for s in ["আমি ঢাকায় থাকি", "a, b. c!", "Dhaka ২০২৪ — শহর"] {
            assert_eq!(count_words(s), segment(s).len(), "mismatch for {s:?}");
        }
    }

    #[test]
    fn drops_punctuation() {
        assert_eq!(terms("a, b. c!", false), vec!["a", "b", "c"]);
    }

    #[test]
    fn stems_per_script() {
        assert_eq!(terms("running ছাত্রদের", true), vec!["run", "ছাত্র"]);
    }

    #[test]
    fn query_terms_are_subset_of_doc_terms() {
        let text = "ভাষা আন্দোলন ১৯৫২ সালে Dhaka";
        let doc: Vec<String> = terms(text, true);
        for q in ["ভাষা", "আন্দোলন", "১৯৫২", "dhaka"] {
            for t in terms(q, true) {
                assert!(doc.contains(&t), "query term {t:?} missing from {doc:?}");
            }
        }
    }
}
