//! Tokenization, normalization and lexical classification.

pub mod token;
pub mod tokenize;

pub use token::{Token, TokenKind};
pub use tokenize::tokenize;
pub mod category;
pub mod english;
pub mod lattice;
pub mod lexicon;

pub use category::{CategoryKind, LexCategory, Prep, Quantifier, QuestionWord, TemporalWord};
pub use lattice::{LexLattice, Reading, classify};
pub use lexicon::Lexicon;
