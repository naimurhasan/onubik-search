use std::io::BufRead;

use anyhow::Result;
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
                    match field {
                        Field::Title => p.title.push_str(&value),
                        Field::Ns => p.namespace = value.trim().parse().unwrap_or(p.namespace),
                        Field::Id => p.id = value.trim().parse().unwrap_or(p.id),
                        Field::Text => p.wikitext.push_str(&value),
                        Field::None => {}
                    }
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
