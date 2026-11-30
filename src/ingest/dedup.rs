use std::collections::HashMap;

use crate::types::DocId;

#[derive(Default)]
pub struct Seen {
    content: HashMap<[u8; 32], DocId>,
    fingerprint: HashMap<u64, DocId>,
}

impl Seen {
    pub fn with_capacity(n: usize) -> Self {
        Self {
            content: HashMap::with_capacity(n),
            fingerprint: HashMap::with_capacity(n),
        }
    }

    pub fn len(&self) -> usize {
        self.content.len()
    }

    pub fn duplicate_of(&self, content: &[u8; 32], fingerprint: u64, id: &DocId) -> Option<DocId> {
        if let Some(first) = self.content.get(content) {
            if first != id {
                return Some(*first);
            }
        }
        if fingerprint != 0 {
            if let Some(first) = self.fingerprint.get(&fingerprint) {
                if first != id {
                    return Some(*first);
                }
            }
        }
        None
    }

    pub fn remember(&mut self, content: [u8; 32], fingerprint: u64, id: DocId) {
        self.content.entry(content).or_insert(id);
        if fingerprint != 0 {
            self.fingerprint.entry(fingerprint).or_insert(id);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn id(n: u8) -> DocId {
        [n; 16]
    }

    fn hash(n: u8) -> [u8; 32] {
        [n; 32]
    }

    #[test]
    fn reports_an_exact_content_duplicate() {
        let mut seen = Seen::default();
        seen.remember(hash(1), 100, id(1));
        assert_eq!(seen.duplicate_of(&hash(1), 999, &id(2)), Some(id(1)));
    }

    #[test]
    fn reports_a_simhash_near_duplicate() {
        let mut seen = Seen::default();
        seen.remember(hash(1), 100, id(1));
        assert_eq!(seen.duplicate_of(&hash(2), 100, &id(2)), Some(id(1)));
    }

    #[test]
    fn a_document_is_never_its_own_duplicate() {
        let mut seen = Seen::default();
        seen.remember(hash(1), 100, id(1));
        assert_eq!(seen.duplicate_of(&hash(1), 100, &id(1)), None);
    }

    #[test]
    fn a_zero_fingerprint_never_matches() {
        let mut seen = Seen::default();
        seen.remember(hash(1), 0, id(1));
        assert_eq!(seen.duplicate_of(&hash(9), 0, &id(2)), None);
    }

    #[test]
    fn the_first_document_wins() {
        let mut seen = Seen::default();
        seen.remember(hash(1), 100, id(1));
        seen.remember(hash(1), 100, id(2));
        assert_eq!(seen.duplicate_of(&hash(1), 100, &id(3)), Some(id(1)));
        assert_eq!(seen.len(), 1);
    }
}
