use crate::text::script::is_bengali;
use crate::text::segment::count_words;
use crate::text::sentence::split_sentences;
use crate::types::Chunk;

const TARGET_TOKENS: usize = 500;
const MAX_TOKENS: usize = 800;
const MIN_TOKENS: usize = 40;

pub fn chunk(body: &str) -> Vec<Chunk> {
    let sections = sections(body);
    let mut out = Vec::new();
    for (path, start, end) in sections {
        for (s, e) in split_section(body, start, end) {
            push_chunk(&mut out, body, &path, s, e);
        }
    }
    merge_tiny(&mut out, body);
    for (i, c) in out.iter_mut().enumerate() {
        c.ord = i as u32;
    }
    out
}

fn sections(body: &str) -> Vec<(String, usize, usize)> {
    let mut out = Vec::new();
    let mut stack: Vec<(usize, String)> = Vec::new();
    let mut current = (String::new(), 0usize);
    for (offset, line) in line_offsets(body) {
        if let Some((level, title)) = parse_heading(line) {
            if offset > current.1 {
                out.push((current.0.clone(), current.1, offset));
            }
            while stack.last().map(|(l, _)| *l >= level).unwrap_or(false) {
                stack.pop();
            }
            stack.push((level, title));
            let path = stack
                .iter()
                .map(|(_, t)| t.as_str())
                .collect::<Vec<_>>()
                .join(" > ");
            current = (path, offset);
        }
    }
    if body.len() > current.1 {
        out.push((current.0, current.1, body.len()));
    }
    out
}

fn line_offsets(body: &str) -> Vec<(usize, &str)> {
    let mut out = Vec::new();
    let mut offset = 0usize;
    for line in body.split_inclusive('\n') {
        out.push((offset, line.trim_end_matches('\n')));
        offset += line.len();
    }
    out
}

fn parse_heading(line: &str) -> Option<(usize, String)> {
    if !line.starts_with('#') {
        return None;
    }
    let level = line.chars().take_while(|c| *c == '#').count();
    let title = line[level..].trim();
    if level > 6 || title.is_empty() {
        return None;
    }
    Some((level, title.to_string()))
}

fn split_section(body: &str, start: usize, end: usize) -> Vec<(usize, usize)> {
    let text = &body[start..end];
    if count_tokens(text) <= MAX_TOKENS {
        return vec![(start, end)];
    }
    let mut out = Vec::new();
    let mut piece_start = start;
    let mut running = 0usize;
    for (a, b) in split_sentences(text) {
        running += count_tokens(&text[a..b]);
        if running >= TARGET_TOKENS {
            out.push((piece_start, start + b));
            piece_start = start + b;
            running = 0;
        }
    }
    if piece_start < end {
        out.push((piece_start, end));
    }
    out
}

fn push_chunk(out: &mut Vec<Chunk>, body: &str, path: &str, start: usize, end: usize) {
    let text = &body[start..end];
    if text.trim().is_empty() {
        return;
    }
    let token_count = count_tokens(text) as u32;
    if token_count == 0 {
        return;
    }
    out.push(Chunk {
        ord: 0,
        heading_path: path.to_string(),
        anchor: anchor_of(path),
        start,
        end,
        lang: if is_bengali(text) { "bn" } else { "en" }.to_string(),
        token_count,
    });
}

fn merge_tiny(chunks: &mut Vec<Chunk>, body: &str) {
    let mut i = 0usize;
    while i + 1 < chunks.len() {
        if (chunks[i].token_count as usize) < MIN_TOKENS
            && chunks[i].heading_path == chunks[i + 1].heading_path
        {
            let next = chunks.remove(i + 1);
            chunks[i].end = next.end;
            chunks[i].token_count = count_tokens(&body[chunks[i].start..chunks[i].end]) as u32;
            continue;
        }
        i += 1;
    }
}

fn anchor_of(path: &str) -> String {
    let last = path.rsplit(" > ").next().unwrap_or("");
    last.chars()
        .map(|c| if c.is_whitespace() { '_' } else { c })
        .collect()
}

fn count_tokens(text: &str) -> usize {
    count_words(text)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn splits_on_headings() {
        let body = "ভূমিকা লেখা।\n## ইতিহাস\nইতিহাসের লেখা।\n## ভাষা\nভাষার লেখা।\n";
        let chunks = chunk(body);
        assert!(chunks.len() >= 3);
        assert!(chunks.iter().any(|c| c.heading_path == "ইতিহাস"));
        assert!(chunks.iter().any(|c| c.heading_path == "ভাষা"));
    }

    #[test]
    fn offsets_slice_back_into_body() {
        let body = "ক লেখা।\n## খ\nগ লেখা।\n";
        for c in chunk(body) {
            assert!(body.get(c.start..c.end).is_some());
            assert!(!body[c.start..c.end].trim().is_empty());
        }
    }

    #[test]
    fn nests_heading_paths() {
        let body = "## ইতিহাস\nলেখা।\n### প্রাচীন\nআরও লেখা।\n";
        let chunks = chunk(body);
        assert!(chunks
            .iter()
            .any(|c| c.heading_path == "ইতিহাস > প্রাচীন"));
    }

    #[test]
    fn ords_are_dense_and_ordered() {
        let body = "## ক\nলেখা।\n## খ\nলেখা।\n## গ\nলেখা।\n";
        let chunks = chunk(body);
        for (i, c) in chunks.iter().enumerate() {
            assert_eq!(c.ord, i as u32);
        }
    }

    #[test]
    fn splits_oversized_sections() {
        let sentence = "এটি একটি বাক্য যা পুনরাবৃত্তি হবে। ";
        let body = format!("## বড়\n{}", sentence.repeat(400));
        let chunks = chunk(&body);
        assert!(chunks.len() > 1);
        assert!(chunks.iter().all(|c| (c.token_count as usize) <= 1600));
    }
}
