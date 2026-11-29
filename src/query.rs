use crate::text::normalize::{fold_token, normalize};
use crate::text::segment::{segment, stem_token};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Unit {
    pub raw: String,
    pub plain: String,
    pub stem: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ParsedQuery {
    pub units: Vec<Unit>,
    pub phrases: Vec<Vec<Unit>>,
    pub excluded: Vec<Unit>,
    pub lang: Option<String>,
}

impl ParsedQuery {
    pub fn is_empty(&self) -> bool {
        self.units.is_empty() && self.phrases.is_empty()
    }

    pub fn all_units(&self) -> Vec<&Unit> {
        self.units
            .iter()
            .chain(self.phrases.iter().flatten())
            .collect()
    }
}

pub fn parse(input: &str) -> ParsedQuery {
    let normalized = normalize(input);
    let mut out = ParsedQuery::default();
    let mut rest = normalized.as_str();
    while let Some(open) = rest.find('"') {
        feed_bare(&mut out, &rest[..open]);
        let after = &rest[open + 1..];
        match after.find('"') {
            Some(close) => {
                let units = units_of(&after[..close]);
                if units.len() > 1 {
                    out.phrases.push(units);
                } else {
                    out.units.extend(units);
                }
                rest = &after[close + 1..];
            }
            None => {
                feed_bare(&mut out, after);
                return out;
            }
        }
    }
    feed_bare(&mut out, rest);
    out
}

fn feed_bare(out: &mut ParsedQuery, text: &str) {
    for word in text.split_whitespace() {
        if let Some(value) = word.strip_prefix("lang:") {
            let v = fold_token(value);
            if !v.is_empty() {
                out.lang = Some(v);
            }
            continue;
        }
        if let Some(value) = word.strip_prefix('-') {
            out.excluded.extend(units_of(value));
            continue;
        }
        out.units.extend(units_of(word));
    }
}

fn units_of(text: &str) -> Vec<Unit> {
    segment(text)
        .into_iter()
        .filter_map(|tok| {
            let plain = fold_token(&tok.term);
            if plain.is_empty() {
                return None;
            }
            Some(Unit {
                raw: tok.term,
                stem: stem_token(&plain),
                plain,
            })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn splits_plain_terms() {
        let q = parse("ভাষা আন্দোলন");
        assert_eq!(q.units.len(), 2);
        assert!(q.phrases.is_empty());
    }

    #[test]
    fn captures_phrases() {
        let q = parse("\"ভাষা আন্দোলন\" ইতিহাস");
        assert_eq!(q.phrases.len(), 1);
        assert_eq!(q.phrases[0].len(), 2);
        assert_eq!(q.units.len(), 1);
    }

    #[test]
    fn handles_exclusion_and_lang() {
        let q = parse("ঢাকা -কলকাতা lang:bn");
        assert_eq!(q.units.len(), 1);
        assert_eq!(q.excluded.len(), 1);
        assert_eq!(q.lang.as_deref(), Some("bn"));
    }

    #[test]
    fn folds_case_and_digits() {
        let q = parse("Dhaka ২০২৪");
        let plains: Vec<&str> = q.units.iter().map(|u| u.plain.as_str()).collect();
        assert_eq!(plains, vec!["dhaka", "2024"]);
    }

    #[test]
    fn unterminated_quote_degrades_to_terms() {
        let q = parse("\"ভাষা আন্দোলন");
        assert!(!q.is_empty());
    }

    #[test]
    fn stems_match_document_analysis() {
        let q = parse("libraries");
        assert_eq!(q.units[0].stem, "librari");
    }
}
