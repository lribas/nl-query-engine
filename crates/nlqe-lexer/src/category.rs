//! Lexical categories.

use nlqe_core::{AggregateFn, Direction, LogicalOp, Relation, TermRef, TimeUnit};

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Quantifier {
    All,
    Every,
    Each,
    Any,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum QuestionWord {
    What,
    Which,
    HowMany,
    HowMuch,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Prep {
    Of,
    In,
    With,
    From,
    For,
    On,
    At,
    Between,
    To,
    By,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum TemporalWord {
    Today,
    Yesterday,
    Tomorrow,
    Last,
    Next,
    This,
    Ago,
    Since,
    Before,
    After,
    During,
    Unit(TimeUnit),
    MonthName(u8),
}

/// One grammatical reading of a word or phrase.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum LexCategory {
    Determiner,
    Quantifier(Quantifier),
    QuestionWord(QuestionWord),
    Command,
    Comparison(Relation),
    Logical(LogicalOp),
    Aggregate(AggregateFn),
    Superlative(Direction),
    OrderMarker,
    Direction(Direction),
    GroupMarker,
    LimitMarker,
    Preposition(Prep),
    Relative,
    Auxiliary,
    Possessive,
    Temporal(TemporalWord),
    Number,
    Literal,
    Date,
    Symbol,
    Punctuation,
    /// Domain vocabulary; the lexer never interprets the reference.
    Term(TermRef),
    /// An open-class word not found in the lexicon.
    Content,
}

/// Payload-free mirror of [`LexCategory`], for grammar patterns.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum CategoryKind {
    Determiner,
    Quantifier,
    QuestionWord,
    Command,
    Comparison,
    Logical,
    Aggregate,
    Superlative,
    OrderMarker,
    Direction,
    GroupMarker,
    LimitMarker,
    Preposition,
    Relative,
    Auxiliary,
    Possessive,
    Temporal,
    Number,
    Literal,
    Date,
    Symbol,
    Punctuation,
    Term,
    Content,
}

impl LexCategory {
    pub fn kind(&self) -> CategoryKind {
        use LexCategory as L;
        match self {
            L::Determiner => CategoryKind::Determiner,
            L::Quantifier(_) => CategoryKind::Quantifier,
            L::QuestionWord(_) => CategoryKind::QuestionWord,
            L::Command => CategoryKind::Command,
            L::Comparison(_) => CategoryKind::Comparison,
            L::Logical(_) => CategoryKind::Logical,
            L::Aggregate(_) => CategoryKind::Aggregate,
            L::Superlative(_) => CategoryKind::Superlative,
            L::OrderMarker => CategoryKind::OrderMarker,
            L::Direction(_) => CategoryKind::Direction,
            L::GroupMarker => CategoryKind::GroupMarker,
            L::LimitMarker => CategoryKind::LimitMarker,
            L::Preposition(_) => CategoryKind::Preposition,
            L::Relative => CategoryKind::Relative,
            L::Auxiliary => CategoryKind::Auxiliary,
            L::Possessive => CategoryKind::Possessive,
            L::Temporal(_) => CategoryKind::Temporal,
            L::Number => CategoryKind::Number,
            L::Literal => CategoryKind::Literal,
            L::Date => CategoryKind::Date,
            L::Symbol => CategoryKind::Symbol,
            L::Punctuation => CategoryKind::Punctuation,
            L::Term(_) => CategoryKind::Term,
            L::Content => CategoryKind::Content,
        }
    }
}
