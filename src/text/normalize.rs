use unicode_segmentation::UnicodeSegmentation;

const ZWNJ: char = '\u{200c}';
const ZWJ: char = '\u{200d}';
const BENGALI_ZERO: u32 = 0x09e6;

pub fn normalize(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let mut pending_space = false;
    for c in input.chars() {
        if c == ZWNJ || c == ZWJ || c == '\u{feff}' {
            continue;
        }
        let c = match c {
            '\u{2018}' | '\u{2019}' | '\u{201b}' => '\'',
            '\u{201c}' | '\u{201d}' => '"',
            '\u{2013}' | '\u{2014}' | '\u{2212}' => '-',
            '\u{00a0}' | '\u{2007}' | '\u{202f}' | '\u{2009}' => ' ',
            other => other,
        };
        if c == ' ' || c == '\t' {
            pending_space = true;
            continue;
        }
        if c == '\n' {
            pending_space = false;
            trim_trailing_spaces(&mut out);
            out.push('\n');
            continue;
        }
        if c.is_control() {
            continue;
        }
        if pending_space {
            if !out.is_empty() && !out.ends_with('\n') {
                out.push(' ');
            }
            pending_space = false;
        }
        out.push(c);
    }
    trim_trailing_spaces(&mut out);
    out
}

pub fn fold_bengali_digit(c: char) -> Option<char> {
    let v = c as u32;
    if (BENGALI_ZERO..BENGALI_ZERO + 10).contains(&v) {
        char::from_u32('0' as u32 + (v - BENGALI_ZERO))
    } else {
        None
    }
}

pub fn fold_token(token: &str) -> String {
    let mut out = String::with_capacity(token.len());
    for c in token.chars() {
        match fold_bengali_digit(c) {
            Some(d) => out.push(d),
            None => out.extend(c.to_lowercase()),
        }
    }
    out
}

fn trim_trailing_spaces(out: &mut String) {
    while out.ends_with(' ') {
        out.pop();
    }
}

pub fn grapheme_count(s: &str) -> usize {
    s.graphemes(true).count()
}

pub fn graphemes(s: &str) -> Vec<&str> {
    s.graphemes(true).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn idempotent() {
        for s in [
            "Hello  World",
            "বাংলা\u{200c}দেশ",
            "২০২৪ সালে",
            "a\u{00a0}b\n\n  c  ",
        ] {
            let once = normalize(s);
            assert_eq!(once, normalize(&once), "not idempotent for {s:?}");
        }
    }

    #[test]
    fn preserves_case_and_bengali_digits_for_display() {
        assert_eq!(normalize("Dhaka ২০২৪"), "Dhaka ২০২৪");
    }

    #[test]
    fn strips_invisible_joiners() {
        assert_eq!(normalize("বাংলা\u{200c}দেশ"), "বাংলাদেশ");
    }

    #[test]
    fn collapses_whitespace() {
        assert_eq!(normalize("a   b\t c"), "a b c");
    }

    #[test]
    fn token_folding_handles_case_and_digits() {
        assert_eq!(fold_token("Dhaka"), "dhaka");
        assert_eq!(fold_token("২০২৪"), "2024");
    }

    #[test]
    fn counts_conjunct_as_one_grapheme() {
        assert_eq!(grapheme_count("ক্ষ"), 1);
    }
}
