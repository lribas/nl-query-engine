//! The token model.

use nlqe_core::Span;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum TokenKind {
    /// A word, including internal hyphens/apostrophes (`e-mail`, `don't`) and the possessive `'s`.
    Word,
    /// A number; `norm` is canonical (`1,000.50` → `1000.50`).
    Number,
    /// A double-quoted string; `norm` is the inner text, case preserved.
    Quoted,
    /// An ISO date `YYYY-MM-DD`.
    Date,
    /// A comparison symbol: `>= <= != > < =`.
    Symbol,
    /// Punctuation: `, ( ) ; :`.
    Punct,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Token {
    pub kind: TokenKind,
    /// The original source text of the token.
    pub text: String,
    /// The normalized form used for matching.
    pub norm: String,
    pub span: Span,
}
