const RULES: &[(&str, &[&str])] = &[
    ("kkh", &["ক্ষ"]),
    ("sshw", &["শ্ব"]),
    ("ssh", &["শ্ব", "শ", "ষ"]),
    ("shw", &["শ্ব"]),
    ("shsh", &["শ্ব", "শ"]),
    ("sw", &["স্ব"]),
    ("dw", &["দ্ব"]),
    ("tw", &["ত্ব"]),
    ("nw", &["ন্ব"]),
    ("mw", &["ম্ব"]),
    ("bb", &["ব্ব"]),
    ("tt", &["ত্ত"]),
    ("dd", &["দ্দ"]),
    ("nn", &["ন্ন"]),
    ("ll", &["ল্ল"]),
    ("mm", &["ম্ম"]),
    ("kk", &["ক্ক"]),
    ("jj", &["জ্জ"]),
    ("rz", &["র্য"]),
    ("ngg", &["ঙ্গ"]),
    ("chh", &["ছ"]),
    ("shh", &["ষ", "শ"]),
    ("ssh", &["শ", "ষ"]),
    ("jjh", &["ঝ"]),
    ("ddh", &["ধ", "ঢ"]),
    ("tth", &["থ", "ঠ"]),
    ("sh", &["শ", "ষ", "স"]),
    ("ch", &["চ"]),
    ("jh", &["ঝ"]),
    ("bh", &["ভ"]),
    ("dh", &["ধ", "ঢ"]),
    ("th", &["থ", "ঠ"]),
    ("ph", &["ফ"]),
    ("kh", &["খ"]),
    ("gh", &["ঘ"]),
    ("ng", &["ং", "ঙ"]),
    ("rr", &["ড়", "র"]),
    ("oi", &["ৈ"]),
    ("ou", &["ৌ"]),
    ("aa", &["া"]),
    ("ee", &["ী", "ি"]),
    ("oo", &["ূ", "ু"]),
    ("k", &["ক"]),
    ("g", &["গ"]),
    ("c", &["চ", "ক"]),
    ("j", &["জ", "য"]),
    ("t", &["ত", "ট"]),
    ("d", &["দ", "ড"]),
    ("n", &["ন", "ণ"]),
    ("p", &["প"]),
    ("f", &["ফ"]),
    ("b", &["ব", "ভ"]),
    ("m", &["ম"]),
    ("z", &["য", "জ"]),
    ("r", &["র", "ড়"]),
    ("l", &["ল"]),
    ("s", &["স", "শ", "ষ"]),
    ("h", &["হ"]),
    ("y", &["য়", "য"]),
    ("w", &["ও"]),
    ("v", &["ভ"]),
    ("a", &["া", ""]),
    ("i", &["ি", "ী"]),
    ("u", &["ু", "ূ"]),
    ("e", &["ে"]),
    ("o", &["ো", ""]),
];

const INDEPENDENT: &[(&str, &str)] = &[
    ("া", "আ"),
    ("ি", "ই"),
    ("ী", "ঈ"),
    ("ু", "উ"),
    ("ূ", "ঊ"),
    ("ে", "এ"),
    ("ৈ", "ঐ"),
    ("ো", "ও"),
    ("ৌ", "ঔ"),
];

pub const HASANTA: &str = "\u{09cd}";

const VOWEL_PIECES: &[&str] = &[
    "া", "ি", "ী", "ু", "ূ", "ে", "ৈ", "ো", "ৌ", "ৃ", "আ", "ই", "ঈ", "উ", "ঊ", "এ", "ঐ", "ও",
    "ঔ", "অ", "ং", "",
];

pub fn is_consonant(piece: &str) -> bool {
    !piece.is_empty() && !VOWEL_PIECES.contains(&piece)
}

pub fn matching_rules(rest: &str, at_start: bool) -> Vec<(usize, Vec<&'static str>)> {
    let mut out: Vec<(usize, Vec<&'static str>)> = RULES
        .iter()
        .filter(|(from, _)| rest.starts_with(from))
        .map(|(from, options)| {
            let pieces = options
                .iter()
                .map(|p| if at_start { independent(p) } else { *p })
                .collect();
            (from.len(), pieces)
        })
        .collect();
    out.sort_by(|a, b| b.0.cmp(&a.0));
    out
}

fn independent(sign: &str) -> &str {
    INDEPENDENT
        .iter()
        .find(|(s, _)| *s == sign)
        .map(|(_, i)| *i)
        .unwrap_or(sign)
}

pub fn looks_latin(text: &str) -> bool {
    let mut letters = 0;
    let mut ascii = 0;
    for c in text.chars().filter(|c| c.is_alphabetic()) {
        letters += 1;
        if c.is_ascii() {
            ascii += 1;
        }
    }
    letters > 0 && ascii == letters
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn maps_common_words() {
        let (_, options) = matching_rules("bangla", true).remove(0);
        assert!(options.contains(&"ব"));
    }

    #[test]
    fn offers_the_ambiguous_alternative() {
        let (_, options) = matching_rules("dhaka", false).remove(0);
        assert!(options.contains(&"ঢ") && options.contains(&"ধ"), "got {options:?}");
    }

    #[test]
    fn initial_vowel_becomes_independent() {
        let (_, options) = matching_rules("amar", true).remove(0);
        assert!(options.contains(&"আ"), "got {options:?}");
        let (_, mid) = matching_rules("amar", false).remove(0);
        assert!(mid.contains(&"া"), "got {mid:?}");
    }

    #[test]
    fn exposes_rules_for_guided_search() {
        let rules = matching_rules("dhaka", true);
        let (used, options) = &rules[0];
        assert_eq!(*used, 2);
        assert!(options.contains(&"ঢ") && options.contains(&"ধ"));
        assert!(matching_rules("", false).is_empty());
    }

    #[test]
    fn offers_every_matching_rule_longest_first() {
        let rules = matching_rules("ddho", false);
        assert!(rules.len() >= 2, "got {rules:?}");
        assert_eq!(rules[0].0, 3);
        assert!(rules.iter().any(|(used, _)| *used == 1));
    }

    #[test]
    fn classifies_consonants_and_vowels() {
        assert!(is_consonant("ক") && is_consonant("ঢ"));
        assert!(!is_consonant("া") && !is_consonant("আ") && !is_consonant(""));
    }

    #[test]
    fn detects_latin_queries() {
        assert!(looks_latin("amar sonar bangla"));
        assert!(!looks_latin("আমার সোনার বাংলা"));
    }
}
