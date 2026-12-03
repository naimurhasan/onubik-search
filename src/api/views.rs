use maud::{html, Markup, PreEscaped, DOCTYPE};

use crate::store::catalog::DocRow;
use crate::types::{Correction, Results};

const STYLE: &str = r#"
:root{--bg:#fff;--fg:#1a1a1a;--muted:#5b6471;--link:#1a4ed8;--line:#e3e6ea;--mark:#fff3a3;--card:#fafbfc}
@media (prefers-color-scheme:dark){:root:not([data-theme=light]){--bg:#13151a;--fg:#e8eaed;--muted:#9aa3b2;--link:#8ab4f8;--line:#2a2e37;--mark:#5c4b00;--card:#1a1d24}}
*{box-sizing:border-box}
body{margin:0;background:var(--bg);color:var(--fg);font:16px/1.65 -apple-system,BlinkMacSystemFont,"Segoe UI","Noto Sans Bengali",system-ui,sans-serif}
.wrap{max-width:760px;margin:0 auto;padding:24px 16px 64px}
header{display:flex;gap:12px;align-items:baseline;margin-bottom:18px}
h1{font-size:20px;margin:0;letter-spacing:-.01em}
h1 a{color:var(--fg);text-decoration:none}
.tag{font-size:12px;color:var(--muted)}
form{display:flex;gap:8px;margin:0 0 20px}
input[type=search]{flex:1;min-width:0;padding:11px 14px;font-size:16px;border:1px solid var(--line);border-radius:8px;background:var(--card);color:var(--fg)}
input[type=search]:focus{outline:2px solid var(--link);outline-offset:-1px}
button{padding:11px 18px;font-size:15px;border:0;border-radius:8px;background:var(--link);color:#fff;cursor:pointer}
.meta{font-size:13px;color:var(--muted);margin-bottom:18px}
.correction{padding:10px 12px;border:1px solid var(--line);border-radius:8px;background:var(--card);margin-bottom:18px;font-size:15px}
.correction a{color:var(--link)}
.hit{padding:14px 0;border-top:1px solid var(--line)}
.hit h2{font-size:17px;margin:0 0 3px;font-weight:600;line-height:1.35}
.hit h2 a{color:var(--link);text-decoration:none}
.hit h2 a:hover{text-decoration:underline}
.crumb{font-size:12.5px;color:var(--muted);margin-bottom:5px;word-break:break-all}
.snip{font-size:14.5px;color:var(--fg)}
.tools{font-size:12.5px;margin-top:6px}
.tools a{color:var(--muted);margin-right:12px}
mark{background:var(--mark);color:inherit;padding:0 1px;border-radius:2px}
.banner{border:1px solid var(--line);background:var(--card);border-radius:8px;padding:12px 14px;margin-bottom:22px;font-size:13.5px;color:var(--muted)}
.banner b{color:var(--fg)}
.banner a{color:var(--link)}
.doc{font-size:16px}
.doc h1,.doc h2,.doc h3{line-height:1.3;margin:1.4em 0 .5em}
.doc h1{font-size:23px}.doc h2{font-size:20px}.doc h3{font-size:17px}
.doc table{border-collapse:collapse}.doc td,.doc th{border:1px solid var(--line);padding:4px 8px}
.doc .target{outline:2px solid var(--link);outline-offset:6px;border-radius:4px}
.empty{color:var(--muted);padding:20px 0}
footer{margin-top:36px;font-size:12px;color:var(--muted)}
"#;

fn shell(title: &str, body: Markup) -> Markup {
    html! {
        (DOCTYPE)
        html lang="en" {
            head {
                meta charset="utf-8";
                meta name="viewport" content="width=device-width, initial-scale=1";
                meta name="robots" content="noindex";
                title { (title) }
                style { (PreEscaped(STYLE)) }
            }
            body { div.wrap { (body) } }
        }
    }
}

fn search_form(value: &str) -> Markup {
    html! {
        form action="/search" method="get" role="search" {
            input type="search" name="q" value=(value) placeholder="Search in Bangla or English, or type banglish…"
                  autocomplete="off" autofocus aria-label="Search";
            button type="submit" { "Search" }
        }
    }
}

fn header() -> Markup {
    html! {
        header {
            h1 { a href="/" { "Onubik" } }
            span.tag { "Bangla + English search" }
        }
    }
}

pub fn home(generation: u32, docs: i64, chunks: i64) -> Markup {
    shell(
        "Onubik Search",
        html! {
            (header())
            (search_form(""))
            p.meta {
                "Generation " (generation) " · " (docs) " documents · " (chunks) " chunks indexed."
            }
            p.empty {
                "Try a Bangla query, an English one, a typo, or banglish like "
                code { "amar sonar bangla" } "."
            }
        },
    )
}

pub fn results(r: &Results) -> Markup {
    shell(
        &format!("{} — Onubik", r.query),
        html! {
            (header())
            (search_form(&r.query))
            (correction_notice(r))
            p.meta {
                (r.hits.len()) " results · " (r.took_ms) " ms"
                @for (name, us) in &r.stage_us {
                    " · " (name) " " (format!("{:.1}", *us as f64 / 1000.0)) "ms"
                }
            }
            @if r.hits.is_empty() {
                p.empty { "No results." }
            }
            @for hit in &r.hits {
                div.hit {
                    h2 { a href=(hit.canonical_uri) rel="noopener noreferrer" { (hit.title) } }
                    div.crumb {
                        (display_uri(&hit.canonical_uri))
                        @if !hit.heading_path.is_empty() { " › " (hit.heading_path) }
                    }
                    div.snip { (PreEscaped(&hit.snippet)) }
                    div.tools {
                        a href=(format!("/cache/{}?q={}&chunk={}",
                                        hit.doc_id, urlencode(&r.effective_query), hit.chunk_ord)) {
                            "Cached"
                        }
                        a href=(format!("/cache/{}?view=chunks&q={}",
                                        hit.doc_id, urlencode(&r.effective_query))) {
                            "Chunks"
                        }
                        a href=(format!("/cache/{}?view=terms&q={}&chunk={}",
                                        hit.doc_id, urlencode(&r.effective_query), hit.chunk_ord)) {
                            "Terms"
                        }
                        span { (format!("score {:.2}", hit.score)) }
                    }
                }
            }
        },
    )
}

fn correction_notice(r: &Results) -> Markup {
    html! {
        @match &r.correction {
            Correction::AutoCorrected { applied, original } => {
                div.correction {
                    "Showing results for " b { (applied) } ". "
                    a href=(format!("/search?q={}&nocorrect=1", urlencode(original))) {
                        "Search instead for " i { (original) }
                    }
                }
            }
            Correction::DidYouMean { suggestion } => {
                div.correction {
                    "Did you mean "
                    a href=(format!("/search?q={}", urlencode(suggestion))) { b { (suggestion) } }
                    "?"
                }
            }
            Correction::None => {}
        }
    }
}

pub fn cached(doc: &DocRow, q: &str, body: Markup, hits: usize, chunk: Option<u32>) -> Markup {
    shell(
        &format!("Cached: {} — Onubik", doc.title),
        html! {
            (header())
            div.banner {
                "Onubik cached snapshot · taken " (date(doc.snapshot_at)) br;
                "Source: "
                a href=(&doc.canonical_uri) rel="noopener noreferrer" { (display_uri(&doc.canonical_uri)) }
                br;
                "Dataset: " (doc.source_name) " · " (doc.licence) " · " (doc.attribution)
                br;
                "Language: " (doc.lang)
                @if !q.is_empty() {
                    br;
                    (hits) " matches for " b { (q) }
                    @if let Some(ord) = chunk {
                        " · "
                        a href=(format!("#chunk-{ord}")) { "jump to the matching section" }
                    }
                }
                br;
                a href=(format!("/cache/{}?view=chunks&q={}", hex(doc), urlencode(q))) { "view chunks" }
                " · "
                a href=(format!("/cache/{}?view=raw", hex(doc))) { "raw markdown" }
            }
            div.doc { (body) }
            footer { "Served from Onubik's own packfile store, not from the live site." }
        },
    )
}

pub struct ChunkView {
    pub ord: u32,
    pub heading: String,
    pub anchor: String,
    pub tokens: u32,
    pub lang: String,
    pub preview: String,
}

pub fn chunk_list(doc: &DocRow, rows: &[ChunkView]) -> Markup {
    shell(
        &format!("Chunks: {} — Onubik", doc.title),
        html! {
            (header())
            div.banner {
                "Indexed chunks of " b { (doc.title) } " · " (rows.len()) " chunks" br;
                a href=(format!("/cache/{}", hex(doc))) { "back to cached page" }
            }
            @for row in rows {
                div.hit id=(format!("chunk-{}", row.ord)) {
                    div.crumb {
                        "#" (row.ord) " · " (row.tokens) " tokens · " (row.lang)
                        @if !row.heading.is_empty() { " · " (row.heading) }
                        @if !row.anchor.is_empty() { " · #" (row.anchor) }
                    }
                    div.snip { (PreEscaped(&row.preview)) }
                    div.tools {
                        a href=(format!("/cache/{}?view=terms&chunk={}", hex(doc), row.ord)) {
                            "terms"
                        }
                    }
                }
            }
        },
    )
}

pub fn term_list(doc: &DocRow, ord: u32, terms: &[String]) -> Markup {
    shell(
        &format!("Terms: {} — Onubik", doc.title),
        html! {
            (header())
            div.banner {
                "Terms the analyzer produced for chunk #" (ord) " of " b { (doc.title) } br;
                (terms.len()) " tokens" br;
                a href=(format!("/cache/{}", hex(doc))) { "back to cached page" }
            }
            div.snip { (terms.join(" · ")) }
        },
    )
}

pub fn message(title: &str, text: &str) -> Markup {
    shell(
        title,
        html! {
            (header())
            (search_form(""))
            p.empty { (text) }
        },
    )
}

fn hex(doc: &DocRow) -> String {
    crate::types::doc_id_hex(&doc.doc_id)
}

fn date(ts: i64) -> String {
    let days = ts / 86_400;
    let (y, m, d) = civil_from_days(days);
    format!("{y:04}-{m:02}-{d:02}")
}

fn civil_from_days(z: i64) -> (i64, u32, u32) {
    let z = z + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    (if m <= 2 { y + 1 } else { y }, m, d)
}

pub fn display_uri(s: &str) -> String {
    let bytes = s.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        match bytes[i] {
            b'%' if i + 2 < bytes.len() => {
                match u8::from_str_radix(&s[i + 1..i + 3], 16) {
                    Ok(b) => {
                        out.push(b);
                        i += 3;
                    }
                    Err(_) => {
                        out.push(bytes[i]);
                        i += 1;
                    }
                }
            }
            b'_' => {
                out.push(b' ');
                i += 1;
            }
            b => {
                out.push(b);
                i += 1;
            }
        }
    }
    String::from_utf8(out).unwrap_or_else(|_| s.to_string())
}

pub fn urlencode(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for b in s.bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'~') {
            out.push(b as char);
        } else if b == b' ' {
            out.push('+');
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

#[cfg(test)]
mod uri_tests {
    use super::display_uri;

    #[test]
    fn percent_escapes_become_readable_text() {
        assert_eq!(
            display_uri("https://bn.wikipedia.org/wiki/%E0%A6%A2%E0%A6%BE%E0%A6%95%E0%A6%BE"),
            "https://bn.wikipedia.org/wiki/ঢাকা"
        );
    }

    #[test]
    fn underscores_become_spaces_and_plain_urls_survive() {
        assert_eq!(
            display_uri("https://en.wikipedia.org/wiki/Albert_Einstein"),
            "https://en.wikipedia.org/wiki/Albert Einstein"
        );
    }

    #[test]
    fn a_malformed_escape_is_left_alone() {
        assert_eq!(display_uri("https://x.test/a%zz%"), "https://x.test/a%zz%");
    }
}
