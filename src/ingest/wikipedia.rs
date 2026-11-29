use std::io::BufRead;

use anyhow::Result;
use crate::ingest::entity;
use quick_xml::events::Event;
use quick_xml::Reader;

#[derive(Debug, Default, Clone)]
pub struct Page {
    pub id: i64,
    pub title: String,
    pub namespace: i64,
    pub redirect: bool,
    pub wikitext: String,
}

impl Page {
    pub fn is_article(&self) -> bool {
        self.namespace == 0 && !self.redirect && !self.wikitext.trim().is_empty()
    }
}

fn push_field(p: &mut Page, field: Field, value: &str) {
    match field {
        Field::Title => p.title.push_str(value),
        Field::Ns => p.namespace = value.trim().parse().unwrap_or(p.namespace),
        Field::Id => p.id = value.trim().parse().unwrap_or(p.id),
        Field::Text => p.wikitext.push_str(value),
        Field::None => {}
    }
}

pub fn for_each_page<R, F>(reader: R, mut handle: F) -> Result<()>
where
    R: BufRead,
    F: FnMut(Page) -> Result<bool>,
{
    let mut xml = Reader::from_reader(reader);
    xml.config_mut().trim_text(false);
    let mut buf = Vec::new();
    let mut page: Option<Page> = None;
    let mut field = Field::None;
    let mut depth_in_page = 0usize;

    loop {
        match xml.read_event_into(&mut buf)? {
            Event::Start(e) => {
                let name = e.name();
                let tag: &str = name.as_ref();
                match tag {
                    "page" => {
                        page = Some(Page::default());
                        depth_in_page = 0;
                    }
                    "revision" | "contributor" => depth_in_page += 1,
                    "title" if page.is_some() => field = Field::Title,
                    "ns" if page.is_some() => field = Field::Ns,
                    "id" if page.is_some() && depth_in_page == 0 => field = Field::Id,
                    "text" if page.is_some() => field = Field::Text,
                    _ => {}
                }
            }
            Event::Empty(e) => {
                let name = e.name();
                let tag: &str = name.as_ref();
                if tag == "redirect" {
                    if let Some(p) = page.as_mut() {
                        p.redirect = true;
                    }
                }
            }
            Event::Text(t) => {
                if field == Field::None {
                    buf.clear();
                    continue;
                }
                let value = t.xml10_content();
                if let Some(p) = page.as_mut() {
                    push_field(p, field, &value);
                }
            }
            Event::GeneralRef(r) => {
                if field == Field::None {
                    buf.clear();
                    continue;
                }
                let value = match r.resolve_char_ref() {
                    Ok(Some(c)) => c.to_string(),
                    _ => entity::named(&r.xml10_content()),
                };
                if let Some(p) = page.as_mut() {
                    push_field(p, field, &value);
                }
            }
            Event::End(e) => {
                let name = e.name();
                let tag: &str = name.as_ref();
                match tag {
                    "revision" | "contributor" => {
                        depth_in_page = depth_in_page.saturating_sub(1);
                        field = Field::None;
                    }
                    "page" => {
                        if let Some(p) = page.take() {
                            if !handle(p)? {
                                return Ok(());
                            }
                        }
                        field = Field::None;
                    }
                    _ => field = Field::None,
                }
            }
            Event::Eof => break,
            _ => {}
        }
        buf.clear();
    }
    Ok(())
}

#[derive(PartialEq, Eq, Clone, Copy)]
enum Field {
    None,
    Title,
    Ns,
    Id,
    Text,
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE: &str = r#"<mediawiki>
<page><title>ঢাকা</title><ns>0</ns><id>7</id>
<revision><id>999</id><text xml:space="preserve">ঢাকা হলো [[বাংলাদেশ]]ের রাজধানী।</text></revision>
</page>
<page><title>আলাপ:ঢাকা</title><ns>1</ns><id>8</id>
<revision><id>1000</id><text>আলোচনা</text></revision></page>
<page><title>Dacca</title><ns>0</ns><id>9</id><redirect title="ঢাকা" />
<revision><id>1001</id><text>#REDIRECT [[ঢাকা]]</text></revision></page>
</mediawiki>"#;

    fn parse_all() -> Vec<Page> {
        let mut out = Vec::new();
        for_each_page(SAMPLE.as_bytes(), |p| {
            out.push(p);
            Ok(true)
        })
        .unwrap();
        out
    }

    #[test]
    fn reads_all_pages() {
        assert_eq!(parse_all().len(), 3);
    }

    #[test]
    fn captures_fields_of_an_article() {
        let pages = parse_all();
        let first = &pages[0];
        assert_eq!(first.title, "ঢাকা");
        assert_eq!(first.namespace, 0);
        assert_eq!(first.id, 7);
        assert!(first.wikitext.contains("রাজধানী"));
        assert!(first.is_article());
    }

    #[test]
    fn page_id_is_not_overwritten_by_revision_id() {
        assert_eq!(parse_all()[0].id, 7);
    }

    #[test]
    fn filters_non_article_namespaces_and_redirects() {
        let pages = parse_all();
        assert!(!pages[1].is_article());
        assert!(pages[2].redirect);
        assert!(!pages[2].is_article());
    }

    #[test]
    fn stops_when_handler_returns_false() {
        let mut count = 0usize;
        for_each_page(SAMPLE.as_bytes(), |_| {
            count += 1;
            Ok(false)
        })
        .unwrap();
        assert_eq!(count, 1);
    }
}

#[cfg(test)]
mod entity_tests {
    use super::*;

    const DUMP: &str = r#"<mediawiki><page><title>AT&amp;T</title><ns>0</ns>
<revision><id>7</id><text xml:space="preserve">[[&lt;!--1952 Summer Olympics--&gt;১৯৫২ গ্রীষ্মকালীন অলিম্পিক|১৯৫২]] আর &amp; আরও &#2534; শেষ।</text></revision></page></mediawiki>"#;

    fn first_page() -> Page {
        let mut out = None;
        for_each_page(DUMP.as_bytes(), |p| {
            out = Some(p.clone());
            Ok(false)
        })
        .unwrap();
        out.unwrap()
    }

    #[test]
    fn entity_references_survive_instead_of_vanishing() {
        let page = first_page();
        assert_eq!(page.title, "AT&T", "ampersand dropped from the title");
        assert!(page.wikitext.contains("<!--"), "got {:?}", page.wikitext);
        assert!(page.wikitext.contains("-->"), "got {:?}", page.wikitext);
        assert!(page.wikitext.contains(" & "), "bare ampersand lost");
        assert!(page.wikitext.contains('০'), "numeric char ref lost");
    }

    #[test]
    fn a_commented_link_target_resolves_to_the_real_article() {
        let page = first_page();
        let (_md, links) = crate::wikitext::to_markdown(&page.wikitext);
        assert_eq!(links.len(), 1, "got {links:?}");
        assert_eq!(links[0].dst_key, "১৯৫২_গ্রীষ্মকালীন_অলিম্পিক");
    }
}
