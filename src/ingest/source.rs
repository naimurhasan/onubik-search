use crate::store::catalog::{now, SourceMeta};

const WIKIS: &[(&str, &str, &str, &str)] = &[
    (
        "bnwiki",
        "wikipedia-bn",
        "bn.wikipedia.org",
        "বাংলা উইকিপিডিয়া অবদানকারীগণ · Bangla Wikipedia contributors",
    ),
    (
        "enwiki",
        "wikipedia-en",
        "en.wikipedia.org",
        "English Wikipedia contributors",
    ),
];

pub fn for_dump(file_name: &str) -> SourceMeta {
    let (name, host, attribution) = WIKIS
        .iter()
        .find(|(prefix, _, _, _)| file_name.starts_with(prefix))
        .map(|(_, name, host, attribution)| (*name, *host, *attribution))
        .unwrap_or(("wikipedia-bn", "bn.wikipedia.org", "Wikipedia contributors"));
    SourceMeta {
        kind: "dataset".into(),
        name: name.into(),
        home_url: format!("https://{host}/"),
        url_template: format!("https://{host}/wiki/{{title}}"),
        licence: "CC-BY-SA-4.0".into(),
        attribution: attribution.into(),
        snapshot_at: now(),
    }
}

pub fn canonical_uri(template: &str, key: &str) -> String {
    template.replace("{title}", &percent_encode(key))
}

fn percent_encode(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for b in s.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' | b'/' | b':' => {
                out.push(b as char)
            }
            _ => out.push_str(&format!("%{b:02X}")),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn picks_the_wiki_from_the_dump_name() {
        let bn = for_dump("bnwiki-latest-pages-articles.xml.bz2");
        assert_eq!(bn.name, "wikipedia-bn");
        assert_eq!(bn.url_template, "https://bn.wikipedia.org/wiki/{title}");

        let en = for_dump("enwiki-latest-pages-articles.xml.bz2");
        assert_eq!(en.name, "wikipedia-en");
        assert_eq!(en.url_template, "https://en.wikipedia.org/wiki/{title}");
    }

    #[test]
    fn unknown_dumps_fall_back_without_panicking() {
        let other = for_dump("something-else.xml.bz2");
        assert_eq!(other.name, "wikipedia-bn");
    }

    #[test]
    fn rebuilds_the_url_from_a_bare_key() {
        let bn = for_dump("bnwiki-latest-pages-articles.xml.bz2");
        assert_eq!(
            canonical_uri(&bn.url_template, "ঢাকা"),
            "https://bn.wikipedia.org/wiki/%E0%A6%A2%E0%A6%BE%E0%A6%95%E0%A6%BE"
        );
        let en = for_dump("enwiki-latest-pages-articles.xml.bz2");
        assert_eq!(
            canonical_uri(&en.url_template, "Dhaka_University"),
            "https://en.wikipedia.org/wiki/Dhaka_University"
        );
    }

    #[test]
    fn a_bare_key_is_far_smaller_than_its_encoded_url() {
        let bn = for_dump("bnwiki-latest-pages-articles.xml.bz2");
        let key = "ঢাকা";
        assert!(canonical_uri(&bn.url_template, key).len() > key.len() * 4);
    }
}
