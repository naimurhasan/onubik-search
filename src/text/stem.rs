use rust_stemmers::{Algorithm, Stemmer};
use std::sync::OnceLock;

use crate::text::normalize::grapheme_count;

const MIN_STEM_MULTI: usize = 2;
const MIN_STEM_SINGLE: usize = 3;

const BENGALI_SUFFIXES: &[&str] = &[
    "দেরকে", "গুলোকে", "গুলিকে", "খানাতে", "গুলোর", "গুলির", "গুলো", "গুলি", "দিগকে", "টিকে",
    "টাকে", "খানা", "দের", "ছিলাম", "ছিলেন", "ছিলে", "ছিল", "ইয়াছে", "ইতেছে", "ইয়া", "ইতে",
    "তেছে", "ছেন", "ছিস", "ছি", "ছে", "বেন", "বে", "রা", "কে", "তে", "য়ে", "এর", "ের", "টির",
    "টার", "টি", "টা", "খান", "ে", "ই", "ও", "য়", "র",
];

fn english() -> &'static Stemmer {
    static S: OnceLock<Stemmer> = OnceLock::new();
    S.get_or_init(|| Stemmer::create(Algorithm::English))
}

pub fn stem_english(token: &str) -> String {
    english().stem(token).to_string()
}

pub fn stem_bengali(token: &str) -> String {
    let mut current = token;
    loop {
        let mut cut = None;
        for suffix in BENGALI_SUFFIXES {
            if current.len() > suffix.len() && current.ends_with(suffix) {
                let candidate = &current[..current.len() - suffix.len()];
                let floor = if grapheme_count(suffix) <= 1 {
                    MIN_STEM_SINGLE
                } else {
                    MIN_STEM_MULTI
                };
                if grapheme_count(candidate) >= floor {
                    cut = Some(candidate);
                    break;
                }
            }
        }
        match cut {
            Some(next) => current = next,
            None => return current.to_string(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn english_rules() {
        assert_eq!(stem_english("running"), "run");
        assert_eq!(stem_english("libraries"), "librari");
    }

    #[test]
    fn bengali_plurals() {
        assert_eq!(stem_bengali("বইগুলো"), "বই");
        assert_eq!(stem_bengali("ছাত্রদের"), "ছাত্র");
        assert_eq!(stem_bengali("শহরে"), "শহর");
    }

    #[test]
    fn never_strips_below_minimum() {
        assert_eq!(stem_bengali("তে"), "তে");
        assert_eq!(stem_bengali("রা"), "রা");
        assert_eq!(stem_bengali("বই"), "বই");
    }

    #[test]
    fn strips_longest_suffix_first() {
        assert_eq!(stem_bengali("ছাত্রদের"), "ছাত্র");
    }

    #[test]
    fn leaves_plain_stems_alone() {
        assert_eq!(stem_bengali("ঢাকা"), "ঢাকা");
    }

    #[test]
    fn single_grapheme_suffixes_need_a_longer_stem() {
        assert_eq!(stem_bengali("শহর"), "শহর");
        assert_eq!(stem_bengali("বই"), "বই");
    }
}
