use std::collections::HashSet;

use crate::types::Link;

pub fn unique(links: &[Link]) -> Vec<&Link> {
    let mut seen: HashSet<&str> = HashSet::with_capacity(links.len());
    links
        .iter()
        .filter(|l| seen.insert(l.dst_key.as_str()))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn link(key: &str, anchor: &str) -> Link {
        Link {
            dst_key: key.into(),
            anchor: anchor.into(),
        }
    }

    #[test]
    fn keeps_the_first_of_each_target() {
        let links = vec![
            link("ঢাকা", "ঢাকা"),
            link("বাংলাদেশ", "দেশ"),
            link("ঢাকা", "রাজধানী"),
        ];
        let out = unique(&links);
        assert_eq!(out.len(), 2);
        assert_eq!(out[0].anchor, "ঢাকা");
        assert_eq!(out[1].dst_key, "বাংলাদেশ");
    }

    #[test]
    fn empty_stays_empty() {
        assert!(unique(&[]).is_empty());
    }
}
