use crate::types::Link;

const DROP_PREFIXES: &[&str] = &[
    "file:",
    "image:",
    "চিত্র:",
    "ছবি:",
    "category:",
    "বিষয়শ্রেণী:",
    "media:",
    "মিডিয়া:",
    "template:",
    "টেমপ্লেট:",
];

pub fn to_markdown(wikitext: &str) -> (String, Vec<Link>) {
    let mut links = Vec::new();
    let stripped = strip_blocks(wikitext);
    let inlined = inline_markup(&stripped, &mut links);
    (clean_lines(&inlined), links)
}

const TAG_SCAN: usize = 80;

fn opens_ref(rest: &str) -> bool {
    let Some(tail) = rest.strip_prefix("<ref") else {
        return false;
    };
    match tail.as_bytes().first() {
        None => false,
        Some(b) => matches!(b, b'>' | b'/' | b' ' | b'\t' | b'\n'),
    }
}

fn after_char(s: &str, at: usize) -> usize {
    match s[at..].chars().next() {
        Some(c) => at + c.len_utf8(),
        None => s.len(),
    }
}

fn ascii_find(haystack: &str, needle: u8, within: usize) -> Option<usize> {
    haystack
        .as_bytes()
        .iter()
        .take(within)
        .position(|b| *b == needle)
}

fn strip_blocks(src: &str) -> String {
    let mut out = String::with_capacity(src.len());
    let bytes = src.as_bytes();
    let mut i = 0usize;
    let mut brace = 0usize;
    let mut table = 0usize;
    while i < bytes.len() {
        let rest = &src[i..];
        if rest.starts_with("<!--") {
            i += rest.find("-->").map(|p| p + 3).unwrap_or(rest.len());
            continue;
        }
        if opens_ref(rest) {
            let Some(tag_end) = ascii_find(rest, b'>', TAG_SCAN) else {
                i += 4;
                continue;
            };
            let after_tag = tag_end + 1;
            if rest[..after_tag].ends_with("/>") {
                i += after_tag;
                continue;
            }
            i += match rest[after_tag..].find("</ref>") {
                Some(close) => after_tag + close + 6,
                None => after_tag,
            };
            continue;
        }
        if rest.starts_with("{{") {
            brace += 1;
            i += 2;
            continue;
        }
        if rest.starts_with("}}") && brace > 0 {
            brace -= 1;
            i += 2;
            continue;
        }
        if rest.starts_with("{|") {
            table += 1;
            i += 2;
            continue;
        }
        if rest.starts_with("|}") && table > 0 {
            table -= 1;
            i += 2;
            continue;
        }
        let c = rest.chars().next().unwrap();
        if brace == 0 && table == 0 {
            out.push(c);
        }
        i += c.len_utf8();
    }
    out
}

fn inline_markup(src: &str, links: &mut Vec<Link>) -> String {
    let mut out = String::with_capacity(src.len());
    let mut i = 0usize;
    while i < src.len() {
        let rest = &src[i..];
        if rest.starts_with("[[") {
            match rest.find("]]") {
                Some(end) => {
                    let inner = &rest[2..end];
                    if let Some(text) = wiki_link(inner, links) {
                        out.push_str(&text);
                    }
                    i += end + 2;
                    continue;
                }
                None => {
                    i += 2;
                    continue;
                }
            }
        }
        if rest.starts_with('[') && rest[1..].starts_with("http") {
            if let Some(end) = rest.find(']') {
                let inner = &rest[1..end];
                let (url, label) = match inner.find(char::is_whitespace) {
                    Some(sp) => (&inner[..sp], inner[after_char(inner, sp)..].trim()),
                    None => (inner, ""),
                };
                links.push(Link {
                    dst_uri: url.to_string(),
                    anchor: label.to_string(),
                });
                out.push_str(if label.is_empty() { url } else { label });
                i += end + 1;
                continue;
            }
        }
        if rest.starts_with("'''") {
            i += 3;
            continue;
        }
        if rest.starts_with("''") {
            i += 2;
            continue;
        }
        if rest.starts_with('<') {
            if let Some(end) = ascii_find(rest, b'>', TAG_SCAN) {
                i += end + 1;
                continue;
            }
        }
        let c = rest.chars().next().unwrap();
        out.push(c);
        i += c.len_utf8();
    }
    out
}

fn wiki_link(inner: &str, links: &mut Vec<Link>) -> Option<String> {
    let lower = inner.to_lowercase();
    if DROP_PREFIXES.iter().any(|p| lower.starts_with(p)) {
        return None;
    }
    let (target, label) = match inner.split_once('|') {
        Some((t, l)) => (t.trim(), l.trim()),
        None => (inner.trim(), inner.trim()),
    };
    if target.is_empty() {
        return None;
    }
    links.push(Link {
        dst_uri: title_to_uri(target),
        anchor: label.to_string(),
    });
    Some(label.to_string())
}

pub fn title_to_uri(title: &str) -> String {
    let path: String = title
        .trim()
        .chars()
        .map(|c| if c == ' ' { '_' } else { c })
        .collect();
    format!("https://bn.wikipedia.org/wiki/{}", percent_encode(&path))
}

fn percent_encode(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for b in s.bytes() {
        let keep = b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-' | b'.' | b'~' | b'/' | b':');
        if keep {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

fn clean_lines(src: &str) -> String {
    let mut out = String::with_capacity(src.len());
    let mut blank = 0usize;
    for raw in src.lines() {
        let line = raw.trim_end();
        let line = list_item(line);
        let line = heading(&line);
        if line.trim().is_empty() {
            blank += 1;
            if blank <= 1 && !out.is_empty() {
                out.push('\n');
            }
            continue;
        }
        blank = 0;
        out.push_str(line.trim_end());
        out.push('\n');
    }
    out
}

fn heading(line: &str) -> String {
    let trimmed = line.trim();
    if !trimmed.starts_with('=') || !trimmed.ends_with('=') || trimmed.len() < 4 {
        return line.to_string();
    }
    let level = trimmed.chars().take_while(|c| *c == '=').count();
    let closing = trimmed.chars().rev().take_while(|c| *c == '=').count();
    if level != closing || level > 6 || trimmed.len() <= level + closing {
        return line.to_string();
    }
    let title = trimmed[level..trimmed.len() - closing].trim();
    if title.is_empty() {
        return String::new();
    }
    format!("{} {}", "#".repeat(level.min(6)), title)
}

fn list_item(line: &str) -> String {
    let trimmed = line.trim_start();
    let depth = trimmed.chars().take_while(|c| *c == '*' || *c == '#').count();
    if depth == 0 || depth > 4 {
        return line.to_string();
    }
    let body = trimmed[depth..].trim();
    if body.is_empty() {
        return String::new();
    }
    format!("{}- {}", "  ".repeat(depth - 1), body)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn converts_headings() {
        let (md, _) = to_markdown("== ইতিহাস ==\nকিছু লেখা।");
        assert!(md.contains("## ইতিহাস"));
    }

    #[test]
    fn extracts_links_and_keeps_label() {
        let (md, links) = to_markdown("দেখুন [[ঢাকা|রাজধানী]] শহর।");
        assert!(md.contains("রাজধানী"));
        assert!(!md.contains("[["));
        assert_eq!(links.len(), 1);
        assert!(links[0].dst_uri.contains("wikipedia.org"));
        assert_eq!(links[0].anchor, "রাজধানী");
    }

    #[test]
    fn drops_templates_and_files() {
        let (md, _) = to_markdown("{{Infobox|a=b}}\n[[File:x.jpg|thumb]]\nবাকি লেখা।");
        assert!(!md.contains("Infobox"));
        assert!(!md.contains("x.jpg"));
        assert!(md.contains("বাকি লেখা।"));
    }

    #[test]
    fn drops_nested_templates() {
        let (md, _) = to_markdown("{{a|{{b|c}}|d}}শেষ");
        assert_eq!(md.trim(), "শেষ");
    }

    #[test]
    fn drops_named_and_self_closing_refs() {
        let (md, _) = to_markdown(
            "ক<ref name=\"density\">{{cite web|url=x}}</ref> খ<ref name=d />\u{20}গ<ref>সূত্র</ref> ঘ",
        );
        assert!(!md.contains("ref"), "got {md:?}");
        assert!(!md.contains("density"), "got {md:?}");
        assert!(md.contains('ক') && md.contains('খ') && md.contains('গ') && md.contains('ঘ'),
                "lost text: {md:?}");
    }

    #[test]
    fn external_links_with_multibyte_whitespace_do_not_panic() {
        let (md, links) = to_markdown("দেখুন [https://example.com\u{a0}লেবেল] শেষ");
        assert!(md.contains("শেষ"), "got {md:?}");
        assert_eq!(links.len(), 1);
        assert_eq!(links[0].dst_uri, "https://example.com");
    }

    #[test]
    fn survives_assorted_malformed_input() {
        for input in [
            "[[",
            "]]",
            "{{",
            "[http://x\u{a0}",
            "<ref",
            "<ref name=\u{a0}>x</ref>",
            "[[ক|\u{a0}]]",
            "=\u{a0}=",
            "*\u{a0}",
            "{|\u{a0}|}",
        ] {
            let _ = to_markdown(input);
        }
    }

    #[test]
    fn degenerate_equals_lines_do_not_panic() {
        for input in ["======", "=", "==", "=====\n==\n= =", "== ==", "===="] {
            let (md, _) = to_markdown(input);
            assert!(!md.contains("# \n"), "got {md:?} for {input:?}");
        }
    }

    #[test]
    fn does_not_mistake_other_tags_for_refs() {
        let (md, _) = to_markdown("ক<references/> খ");
        assert!(md.contains('ক') && md.contains('খ'), "got {md:?}");
    }

    #[test]
    fn unclosed_ref_does_not_eat_the_document() {
        let (md, _) = to_markdown("শুরু<ref>আটকে গেছে মাঝের লেখা শেষ");
        assert!(md.contains("শুরু"), "got {md:?}");
    }

    #[test]
    fn drops_refs_and_tables() {
        let (md, _) = to_markdown("লেখা<ref>সূত্র</ref> আরও\n{|\n| ঘর\n|}\nশেষ");
        assert!(!md.contains("সূত্র"));
        assert!(!md.contains("ঘর"));
        assert!(md.contains("শেষ"));
    }

    #[test]
    fn strips_bold_italic() {
        let (md, _) = to_markdown("'''গুরুত্বপূর্ণ''' এবং ''হেলানো''");
        assert!(!md.contains('\''));
    }

    #[test]
    fn keeps_markdown_headings_out_of_the_list_rule() {
        let (md, _) = to_markdown("=== ভাষা ===\nলেখা।");
        assert!(md.contains("### ভাষা"), "got {md:?}");
        assert!(!md.contains("- ভাষা"));
    }

    #[test]
    fn numbered_wikitext_lists_do_not_become_headings() {
        let (md, _) = to_markdown("# প্রথম\n# দ্বিতীয়\n");
        assert!(md.contains("- প্রথম"), "got {md:?}");
        assert!(!md.contains("# প্রথম"));
    }

    #[test]
    fn heading_then_list_both_convert() {
        let (md, _) = to_markdown("== তালিকা ==\n* ক\n# খ\n");
        assert!(md.contains("## তালিকা"), "got {md:?}");
        assert!(md.contains("- ক"));
        assert!(md.contains("- খ"));
    }

    #[test]
    fn converts_lists() {
        let (md, _) = to_markdown("* প্রথম\n* দ্বিতীয়");
        assert!(md.contains("- প্রথম"));
    }
}
