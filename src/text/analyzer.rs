use tantivy::tokenizer::{Token, TokenStream, Tokenizer};

use crate::text::segment::analyze;

pub const MIXED: &str = "mixed";
pub const MINIMAL: &str = "minimal";

#[derive(Clone, Debug)]
pub struct MixedTokenizer {
    stemming: bool,
}

impl MixedTokenizer {
    pub fn stemmed() -> Self {
        Self { stemming: true }
    }

    pub fn plain() -> Self {
        Self { stemming: false }
    }
}

pub struct VecTokenStream {
    tokens: Vec<Token>,
    cursor: usize,
}

impl TokenStream for VecTokenStream {
    fn advance(&mut self) -> bool {
        self.cursor += 1;
        self.cursor <= self.tokens.len()
    }

    fn token(&self) -> &Token {
        &self.tokens[self.cursor - 1]
    }

    fn token_mut(&mut self) -> &mut Token {
        let i = self.cursor - 1;
        &mut self.tokens[i]
    }
}

impl Tokenizer for MixedTokenizer {
    type TokenStream<'a> = VecTokenStream;

    fn token_stream<'a>(&'a mut self, text: &'a str) -> Self::TokenStream<'a> {
        let tokens = analyze(text, self.stemming)
            .into_iter()
            .enumerate()
            .map(|(position, t)| Token {
                offset_from: t.start,
                offset_to: t.end,
                position,
                text: t.term,
                position_length: 1,
            })
            .collect();
        VecTokenStream { tokens, cursor: 0 }
    }
}
