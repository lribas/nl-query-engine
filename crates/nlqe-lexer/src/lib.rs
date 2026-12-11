//! Tokenization, normalization and lexical classification.

pub mod token;
pub mod tokenize;

pub use token::{Token, TokenKind};
pub use tokenize::tokenize;
