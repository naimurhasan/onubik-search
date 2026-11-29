use crate::text::normalize::graphemes;

const MAX_KEY: usize = 8;

fn class_of(g: &str) -> Option<&'static str> {
    let c = g.chars().next()?;
    let rest: String = g.chars().skip(1).collect();
    let base = match c {
        'শ' | 'ষ' | 'স' => "S",
        'ন' | 'ণ' => "N",
        'জ' | 'য' | 'ঝ' => "J",
        'র' | 'ড' | 'ঢ' if rest.contains('\u{09bc}') => "R",
        'র' => "R",
        'ড' | 'দ' => "D",
        'ঢ' | 'ধ' => "D",
        'ব' | 'ভ' => "B",
        'ক' => "K",
        'খ' | 'হ' => "H",
        'গ' | 'ঘ' => "G",
        'চ' | 'ছ' => "C",
        'ট' | 'ত' | 'থ' | 'ঠ' => "T",
        'প' | 'ফ' => "P",
        'ম' => "M",
        'ল' => "L",
        'ং' | 'ঙ' | 'ঞ' => "NG",
        'ই' | 'ঈ' | 'ি' | 'ী' => "I",
        'উ' | 'ঊ' | 'ু' | 'ূ' => "U",
        'অ' | 'আ' | 'া' => "A",
        'এ' | 'ঐ' | 'ে' | 'ৈ' => "E",
        'ও' | 'ঔ' | 'ো' | 'ৌ' => "O",
        'ঋ' | 'ৃ' => "RI",
        _ => return None,
    };
    Some(base)
}

pub fn bengali_key(word: &str) -> String {
    let mut out = String::new();
    let mut last = "";
    for g in graphemes(word) {
        if let Some(cls) = class_of(g) {
            if cls != last {
                out.push_str(cls);
                last = cls;
            }
        }
    }
    out.chars().take(MAX_KEY).collect()
}

pub fn latin_key(word: &str) -> String {
    let mut out = String::new();
    let mut last = '\0';
    for c in word.chars().filter(|c| c.is_ascii_alphabetic()) {
        let c = c.to_ascii_lowercase();
        let mapped = match c {
            'a' | 'e' | 'i' | 'o' | 'u' | 'y' => continue,
            'b' | 'p' | 'v' | 'f' => 'B',
            'c' | 'k' | 'q' | 'g' => 'K',
            'd' | 't' => 'T',
            's' | 'z' | 'x' => 'S',
            'm' | 'n' => 'N',
            'l' => 'L',
            'r' => 'R',
            'h' | 'w' => continue,
            other => other.to_ascii_uppercase(),
        };
        if mapped != last {
            out.push(mapped);
            last = mapped;
        }
    }
    out.chars().take(MAX_KEY).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn same_sound_collides() {
        assert_eq!(bengali_key("শরীর"), bengali_key("শরির"));
        assert_eq!(bengali_key("বিশ্ব"), bengali_key("বিসস"));
    }

    #[test]
    fn unrelated_words_differ() {
        assert_ne!(bengali_key("ঢাকা"), bengali_key("কলকাতা"));
    }

    #[test]
    fn latin_confusions_collide() {
        assert_eq!(latin_key("principle"), latin_key("principal"));
    }
}
