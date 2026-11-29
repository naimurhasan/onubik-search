use tantivy::schema::{
    IndexRecordOption, Schema, TextFieldIndexing, TextOptions, FAST, INDEXED, STORED, STRING,
};
use tantivy::tokenizer::TextAnalyzer;
use tantivy::Index;

use crate::text::analyzer::{MixedTokenizer, MINIMAL, MIXED};

#[derive(Clone, Copy)]
pub struct Fields {
    pub chunk_id: tantivy::schema::Field,
    pub doc_id64: tantivy::schema::Field,
    pub chunk_ord: tantivy::schema::Field,
    pub static_rank: tantivy::schema::Field,
    pub title: tantivy::schema::Field,
    pub title_exact: tantivy::schema::Field,
    pub headings: tantivy::schema::Field,
    pub body: tantivy::schema::Field,
    pub anchor_in: tantivy::schema::Field,
    pub lang: tantivy::schema::Field,
}

fn analyzed(tokenizer: &str) -> TextOptions {
    TextOptions::default().set_indexing_options(
        TextFieldIndexing::default()
            .set_tokenizer(tokenizer)
            .set_index_option(IndexRecordOption::WithFreqsAndPositions),
    )
}

pub fn build() -> (Schema, Fields) {
    let mut b = Schema::builder();
    let fields = Fields {
        chunk_id: b.add_u64_field("chunk_id", STORED | INDEXED | FAST),
        doc_id64: b.add_u64_field("doc_id64", STORED | FAST),
        chunk_ord: b.add_u64_field("chunk_ord", STORED),
        static_rank: b.add_f64_field("static_rank", STORED),
        title: b.add_text_field("title", analyzed(MIXED)),
        title_exact: b.add_text_field("title_exact", analyzed(MINIMAL)),
        headings: b.add_text_field("headings", analyzed(MIXED)),
        body: b.add_text_field("body", analyzed(MIXED)),
        anchor_in: b.add_text_field("anchor_in", analyzed(MIXED)),
        lang: b.add_text_field("lang", STRING),
    };
    (b.build(), fields)
}

pub fn fields_of(schema: &Schema) -> tantivy::Result<Fields> {
    Ok(Fields {
        chunk_id: schema.get_field("chunk_id")?,
        doc_id64: schema.get_field("doc_id64")?,
        chunk_ord: schema.get_field("chunk_ord")?,
        static_rank: schema.get_field("static_rank")?,
        title: schema.get_field("title")?,
        title_exact: schema.get_field("title_exact")?,
        headings: schema.get_field("headings")?,
        body: schema.get_field("body")?,
        anchor_in: schema.get_field("anchor_in")?,
        lang: schema.get_field("lang")?,
    })
}

pub fn register_tokenizers(index: &Index) {
    let m = index.tokenizers();
    m.register(
        MIXED,
        TextAnalyzer::builder(MixedTokenizer::stemmed()).build(),
    );
    m.register(
        MINIMAL,
        TextAnalyzer::builder(MixedTokenizer::plain()).build(),
    );
}
