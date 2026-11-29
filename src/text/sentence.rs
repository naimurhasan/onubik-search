const DANDA: char = '\u{0964}';
const DOUBLE_DANDA: char = '\u{0965}';

pub fn split_sentences(text: &str) -> Vec<(usize, usize)> {
    let mut out = Vec::new();
    let mut start = 0usize;
    let bytes = text.as_bytes();
    let mut iter = text.char_indices().peekable();
    while let Some((i, c)) = iter.next() {
        let terminal = matches!(c, '!' | '?' | DANDA | DOUBLE_DANDA | '\u{2026}')
            || (c == '.' && ends_sentence(text, i));
        if !terminal {
            continue;
        }
        let mut end = i + c.len_utf8();
        while let Some(&(j, n)) = iter.peek() {
            if matches!(n, '"' | '\'' | ')' | ']' | '!' | '?' | '.') {
                end = j + n.len_utf8();
                iter.next();
            } else {
                break;
            }
        }
        while end < bytes.len() && (bytes[end] == b' ' || bytes[end] == b'\n') {
            end += 1;
        }
        if end > start {
            out.push((start, end));
            start = end;
        }
    }
    if start < text.len() {
        out.push((start, text.len()));
    }
    out
}

fn ends_sentence(text: &str, dot: usize) -> bool {
    let after = &text[dot + 1..];
    let next = after.chars().next();
    match next {
        None => true,
        Some(c) if c == ' ' || c == '\n' => {
            let word = after.trim_start();
            match word.chars().next() {
                None => true,
                Some(n) => n.is_uppercase() || !n.is_ascii(),
            }
        }
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pieces(text: &str) -> Vec<&str> {
        split_sentences(text)
            .into_iter()
            .map(|(a, b)| text[a..b].trim())
            .collect()
    }

    #[test]
    fn splits_on_danda() {
        let t = "আমি ঢাকায় থাকি। তুমি কোথায় থাকো? ভালো।";
        assert_eq!(
            pieces(t),
            vec!["আমি ঢাকায় থাকি।", "তুমি কোথায় থাকো?", "ভালো।"]
        );
    }

    #[test]
    fn splits_english() {
        let t = "One two. Three four! Five.";
        assert_eq!(pieces(t), vec!["One two.", "Three four!", "Five."]);
    }

    #[test]
    fn keeps_decimal_together() {
        assert_eq!(pieces("version 1.5 is out"), vec!["version 1.5 is out"]);
    }

    #[test]
    fn offsets_cover_input() {
        let t = "ক। খ। গ";
        let spans = split_sentences(t);
        assert_eq!(spans.first().map(|s| s.0), Some(0));
        assert_eq!(spans.last().map(|s| s.1), Some(t.len()));
    }
}
