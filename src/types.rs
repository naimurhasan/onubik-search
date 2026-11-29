use serde::{Deserialize, Serialize};

pub type DocId = [u8; 16];

pub fn doc_id(canonical_uri: &str) -> DocId {
    let full = blake3::hash(canonical_uri.as_bytes());
    let mut id = [0u8; 16];
    id.copy_from_slice(&full.as_bytes()[..16]);
    id
}

pub fn doc_id_hex(id: &DocId) -> String {
    id.iter().map(|b| format!("{b:02x}")).collect()
}

pub fn doc_id_from_hex(hex: &str) -> Option<DocId> {
    if hex.len() != 32 {
        return None;
    }
    let mut id = [0u8; 16];
    for (i, slot) in id.iter_mut().enumerate() {
        *slot = u8::from_str_radix(&hex[i * 2..i * 2 + 2], 16).ok()?;
    }
    Some(id)
}

#[derive(Debug, Clone)]
pub struct Link {
    pub dst_key: String,
    pub anchor: String,
}

#[derive(Debug, Clone)]
pub struct Chunk {
    pub ord: u32,
    pub heading_path: String,
    pub anchor: String,
    pub start: usize,
    pub end: usize,
    pub lang: String,
    pub token_count: u32,
}

#[derive(Debug, Clone)]
pub struct Doc {
    pub id: DocId,
    pub uri: String,
    pub canonical_uri: String,
    pub uri_key: String,
    pub title: String,
    pub lang: String,
    pub body: String,
    pub content_hash: [u8; 32],
    pub simhash: u64,
    pub links: Vec<Link>,
    pub chunks: Vec<Chunk>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Hit {
    pub doc_id: String,
    pub title: String,
    pub canonical_uri: String,
    pub heading_path: String,
    pub chunk_ord: u32,
    pub snippet: String,
    pub score: f32,
    pub lang: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum Correction {
    None,
    DidYouMean { suggestion: String },
    AutoCorrected { applied: String, original: String },
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Results {
    pub query: String,
    pub effective_query: String,
    pub correction: Correction,
    pub hits: Vec<Hit>,
    pub took_ms: u64,
    pub stage_us: Vec<(String, u64)>,
}
