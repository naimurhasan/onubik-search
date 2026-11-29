use std::collections::HashSet;

use pulldown_cmark::{html, CowStr, Event, Options, Parser};

use crate::text::segment::analyze;
use crate::text::sentence::split_sentences;

pub fn escape_html(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#39;"),
            other => out.push(other),
        }
    }
    out
}

pub fn mark_terms(text: &str, wanted: &HashSet<String>) -> (String, usize) {
    if wanted.is_empty() {
        return (escape_html(text), 0);
    }
    let mut out = String::with_capacity(text.len() + 32);
    let mut cursor = 0usize;
    let mut hits = 0usize;
    for tok in analyze(text, true) {
        if !wanted.contains(&tok.term) {
            continue;
        }
        if tok.start < cursor {
            continue;
        }
        out.push_str(&escape_html(&text[cursor..tok.start]));
        out.push_str("<mark>");
        out.push_str(&escape_html(&text[tok.start..tok.end]));
        out.push_str("</mark>");
        cursor = tok.end;
        hits += 1;
    }
    out.push_str(&escape_html(&text[cursor..]));
    (out, hits)
}

pub fn snippet(text: &str, wanted: &HashSet<String>, budget: usize) -> String {
    let spans = split_sentences(text);
    if spans.is_empty() {
        let end = clamp_boundary(text, budget);
        return mark_terms(&text[..end], wanted).0;
    }
    let scored = best_window(text, &spans, wanted, budget);
    let (start, end) = scored;
    let mut piece = text[start..end].trim().to_string();
    if piece.chars().count() > budget {
        let cut = clamp_boundary(&piece, budget);
        piece.truncate(cut);
        piece.push('…');
    }
    let prefix = if start > 0 { "… " } else { "" };
    format!("{prefix}{}", mark_terms(&piece, wanted).0)
}

fn best_window(
    text: &str,
    spans: &[(usize, usize)],
    wanted: &HashSet<String>,
    budget: usize,
) -> (usize, usize) {
    let mut best = (spans[0].0, spans[0].1);
    let mut best_score = -1.0f32;
    for i in 0..spans.len() {
        let start = spans[i].0;
        let mut end = spans[i].1;
        let mut j = i;
        while j + 1 < spans.len() && text[start..spans[j + 1].1].chars().count() <= budget {
            j += 1;
            end = spans[j].1;
        }
        let window = &text[start..end];
        let score = window_score(window, wanted, i);
        if score > best_score {
            best_score = score;
            best = (start, end);
        }
    }
    best
}

fn window_score(window: &str, wanted: &HashSet<String>, position: usize) -> f32 {
    if wanted.is_empty() {
        return 1.0 / (1.0 + position as f32);
    }
    let toks = analyze(window, true);
    let mut found: HashSet<&str> = HashSet::new();
    let mut positions: Vec<usize> = Vec::new();
    for (i, t) in toks.iter().enumerate() {
        if wanted.contains(&t.term) {
            found.insert(t.term.as_str());
            positions.push(i);
        }
    }
    if positions.is_empty() {
        return 0.0;
    }
    let coverage = found.len() as f32 / wanted.len() as f32;
    let density = positions.len() as f32 / (toks.len().max(1) as f32);
    let spread = match (positions.first(), positions.last()) {
        (Some(a), Some(b)) if b > a => 1.0 / (1.0 + (b - a) as f32 / positions.len() as f32),
        _ => 1.0,
    };
    coverage * 4.0 + density * 2.0 + spread + 1.0 / (1.0 + position as f32) * 0.5
}

fn clamp_boundary(text: &str, chars: usize) -> usize {
    text.char_indices()
        .nth(chars)
        .map(|(i, _)| i)
        .unwrap_or(text.len())
}

pub fn render_markdown(markdown: &str, wanted: &HashSet<String>) -> (String, usize) {
    let mut options = Options::empty();
    options.insert(Options::ENABLE_TABLES);
    options.insert(Options::ENABLE_STRIKETHROUGH);
    let mut hits = 0usize;
    let events: Vec<Event> = Parser::new_ext(markdown, options)
        .map(|event| match event {
            Event::Text(text) => {
                let (marked, n) = mark_terms(&text, wanted);
                hits += n;
                Event::Html(CowStr::Boxed(marked.into_boxed_str()))
            }
            Event::Html(raw) | Event::InlineHtml(raw) => {
                Event::Text(CowStr::Boxed(raw.to_string().into_boxed_str()))
            }
            other => other,
        })
        .collect();
    let mut out = String::with_capacity(markdown.len() * 2);
    html::push_html(&mut out, events.into_iter());
    (out, hits)
}

pub fn render_markdown_anchored(
    markdown: &str,
    wanted: &HashSet<String>,
    target: Option<(usize, usize, u32)>,
) -> (String, usize) {
    let Some((start, end, ord)) = target else {
        return render_markdown(markdown, wanted);
    };
    let (Some(head), Some(middle), Some(tail)) = (
        markdown.get(..start),
        markdown.get(start..end),
        markdown.get(end..),
    ) else {
        return render_markdown(markdown, wanted);
    };
    let (a, ha) = render_markdown(head, wanted);
    let (b, hb) = render_markdown(middle, wanted);
    let (c, hc) = render_markdown(tail, wanted);
    let joined = format!(
        "{a}<div id=\"chunk-{ord}\" class=\"target\">{b}</div>{c}",
    );
    (joined, ha + hb + hc)
}

pub fn wanted_from(terms: impl IntoIterator<Item = String>) -> HashSet<String> {
    terms.into_iter().filter(|t| !t.is_empty()).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn wanted(items: &[&str]) -> HashSet<String> {
        items.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn escapes_markup_in_text() {
        let (html, _) = mark_terms("<script>alert(1)</script>", &HashSet::new());
        assert!(!html.contains("<script>"));
        assert!(html.contains("&lt;script&gt;"));
    }

    #[test]
    fn marks_stemmed_match_in_original_form() {
        let (html, hits) = mark_terms("ছাত্রদের বই", &wanted(&["ছাত্র"]));
        assert_eq!(hits, 1);
        assert!(html.contains("<mark>ছাত্রদের</mark>"), "got {html}");
    }

    #[test]
    fn snippet_picks_the_window_with_the_query() {
        let text = "প্রথম বাক্য এখানে। দ্বিতীয় বাক্যে ভাষা আন্দোলন আছে। তৃতীয় বাক্য।";
        let out = snippet(text, &wanted(&["আন্দোলন"]), 60);
        assert!(out.contains("<mark>আন্দোলন</mark>"), "got {out}");
    }

    #[test]
    fn snippet_without_terms_returns_opening() {
        let text = "প্রথম বাক্য। দ্বিতীয় বাক্য।";
        let out = snippet(text, &HashSet::new(), 40);
        assert!(out.starts_with("প্রথম"), "got {out}");
    }

    #[test]
    fn markdown_rendering_keeps_structure_and_marks() {
        let (html, hits) = render_markdown("## ইতিহাস\n\nভাষা আন্দোলন হয়।", &wanted(&["ভাষা"]));
        assert!(html.contains("<h2"));
        assert!(html.contains("<mark>ভাষা</mark>"));
        assert_eq!(hits, 1);
    }

    #[test]
    fn anchored_rendering_wraps_the_target_chunk() {
        let md = "ভূমিকা।\n\n## ইতিহাস\n\nভাষা আন্দোলন হয়।\n";
        let start = md.find("## ইতিহাস").unwrap();
        let (html, hits) = render_markdown_anchored(md, &wanted(&["ভাষা"]), Some((start, md.len(), 3)));
        assert!(html.contains("id=\"chunk-3\""), "got {html}");
        assert!(html.contains("<mark>ভাষা</mark>"));
        assert!(html.contains("ভূমিকা"));
        assert_eq!(hits, 1);
    }

    #[test]
    fn anchored_rendering_falls_back_on_bad_offsets() {
        let md = "লেখা।";
        let (html, _) = render_markdown_anchored(md, &HashSet::new(), Some((0, 9999, 1)));
        assert!(html.contains("লেখা"));
        assert!(!html.contains("chunk-1"));
    }

    #[test]
    fn markdown_rendering_escapes_raw_html_in_text() {
        let (html, _) = render_markdown("text with <b>tags</b> inside", &HashSet::new());
        assert!(!html.contains("<b>"));
    }
}
