use crate::chunker::chunk;
use crate::ingest::source;
use crate::ingest::wikipedia::Page;
use crate::simhash::simhash;
use crate::text::normalize::normalize;
use crate::text::script::is_bengali;
use crate::types::{doc_id, Chunk, DocId, Link};
use crate::wikitext::{title_to_key, to_markdown};

pub const MIN_BODY_BYTES: usize = 200;

pub enum Outcome {
    Ready(Box<Prepared>),
    TooShort,
    Broken(i64, String),
}

pub struct Prepared {
    pub id: DocId,
    pub uri_key: String,
    pub canonical_uri: String,
    pub title: String,
    pub lang: String,
    pub body: String,
    pub compressed: Vec<u8>,
    pub content_hash: [u8; 32],
    pub simhash: u64,
    pub links: Vec<Link>,
    pub chunks: Vec<Chunk>,
}

pub fn prepare(page: &Page, url_template: &str, level: i32) -> Outcome {
    let parsed = std::panic::catch_unwind(|| {
        let (markdown, links) = to_markdown(&page.wikitext);
        (normalize(&markdown), links)
    });
    let (body, links) = match parsed {
        Ok(v) => v,
        Err(_) => return Outcome::Broken(page.id, page.title.clone()),
    };
    if body.len() < MIN_BODY_BYTES {
        return Outcome::TooShort;
    }

    let shaped = std::panic::catch_unwind(|| (chunk(&body), simhash(&body)));
    let (chunks, fingerprint) = match shaped {
        Ok(v) => v,
        Err(_) => return Outcome::Broken(page.id, page.title.clone()),
    };
    if chunks.is_empty() {
        return Outcome::TooShort;
    }

    let compressed = match zstd::encode_all(body.as_bytes(), level) {
        Ok(v) => v,
        Err(_) => return Outcome::Broken(page.id, page.title.clone()),
    };

    let uri_key = title_to_key(&page.title);
    let canonical_uri = source::canonical_uri(url_template, &uri_key);
    Outcome::Ready(Box::new(Prepared {
        id: doc_id(&canonical_uri),
        uri_key,
        canonical_uri,
        title: normalize(&page.title),
        lang: if is_bengali(&body) { "bn" } else { "en" }.to_string(),
        content_hash: *blake3::hash(body.as_bytes()).as_bytes(),
        simhash: fingerprint,
        links,
        chunks,
        compressed,
        body,
    }))
}

pub fn prepare_all(pages: &[Page], url_template: &str, level: i32, threads: usize) -> Vec<Outcome> {
    if threads <= 1 || pages.len() < 2 {
        return pages.iter().map(|p| prepare(p, url_template, level)).collect();
    }
    let mut out: Vec<Option<Outcome>> = (0..pages.len()).map(|_| None).collect();
    let stride = pages.len().div_ceil(threads);
    std::thread::scope(|scope| {
        for (pages_part, out_part) in pages.chunks(stride).zip(out.chunks_mut(stride)) {
            scope.spawn(move || {
                for (page, slot) in pages_part.iter().zip(out_part.iter_mut()) {
                    *slot = Some(prepare(page, url_template, level));
                }
            });
        }
    });
    out.into_iter().flatten().collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn page(id: i64, title: &str, wikitext: &str) -> Page {
        Page {
            id,
            title: title.into(),
            namespace: 0,
            redirect: false,
            wikitext: wikitext.into(),
        }
    }

    fn long_article(word: &str) -> String {
        format!("{} ", word).repeat(400)
    }

    #[test]
    fn prepares_a_document_with_everything_filled_in() {
        let p = page(1, "ঢাকা", &long_article("ঢাকা শহর"));
        match prepare(&p, "https://bn.wikipedia.org/wiki/{title}", 6) {
            Outcome::Ready(d) => {
                assert_eq!(d.uri_key, "ঢাকা");
                assert_eq!(d.lang, "bn");
                assert!(!d.chunks.is_empty());
                assert!(!d.compressed.is_empty());
                assert!(d.compressed.len() < d.body.len());
            }
            _ => panic!("expected Ready"),
        }
    }

    #[test]
    fn rejects_stubs() {
        assert!(matches!(
            prepare(&page(2, "Stub", "tiny"), "https://en.wikipedia.org/wiki/{title}", 6),
            Outcome::TooShort
        ));
    }

    #[test]
    fn parallel_matches_serial_exactly() {
        let pages: Vec<Page> = (0..9)
            .map(|i| page(i, &format!("Article {i}"), &long_article(&format!("body {i}"))))
            .collect();
        let tmpl = "https://en.wikipedia.org/wiki/{title}";
        let serial = prepare_all(&pages, tmpl, 6, 1);
        let parallel = prepare_all(&pages, tmpl, 6, 4);
        assert_eq!(serial.len(), parallel.len());
        for (a, b) in serial.iter().zip(parallel.iter()) {
            match (a, b) {
                (Outcome::Ready(x), Outcome::Ready(y)) => {
                    assert_eq!(x.id, y.id);
                    assert_eq!(x.content_hash, y.content_hash);
                    assert_eq!(x.simhash, y.simhash);
                    assert_eq!(x.compressed, y.compressed);
                    assert_eq!(x.chunks.len(), y.chunks.len());
                }
                (Outcome::TooShort, Outcome::TooShort) => {}
                _ => panic!("serial and parallel disagree"),
            }
        }
    }

    #[test]
    fn parallel_preserves_input_order() {
        let pages: Vec<Page> = (0..7)
            .map(|i| page(i, &format!("T{i}"), &long_article(&format!("w{i}"))))
            .collect();
        let out = prepare_all(&pages, "https://en.wikipedia.org/wiki/{title}", 6, 3);
        let keys: Vec<String> = out
            .iter()
            .filter_map(|o| match o {
                Outcome::Ready(d) => Some(d.uri_key.clone()),
                _ => None,
            })
            .collect();
        assert_eq!(keys, vec!["T0", "T1", "T2", "T3", "T4", "T5", "T6"]);
    }
}
