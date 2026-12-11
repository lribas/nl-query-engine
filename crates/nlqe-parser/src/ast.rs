//! The grammatical AST: words and roles, never schema objects.
//!
//! Every node carries the [`Span`] of the source text it came from.
//! Relative temporal expressions stay unresolved; semantic analysis resolves
//! them with an explicit clock.

use nlqe_core::{AggregateFn, Date, Direction, Relation, Span, TermRef, TimeUnit};
use nlqe_lexer::{Prep, Quantifier};

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Form {
    Command,
    Question,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct QueryAst {
    pub form: Form,
    pub request: Request,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Request {
    List { target: NounPhrase },
    Count { target: NounPhrase },
    Measure { measures: Vec<MeasurePhrase>, target: Option<NounPhrase> },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NounPhrase {
    pub quantifier: Option<Quantifier>,
    pub head: TermPhrase,
    pub modifiers: Vec<Modifier>,
    pub grouping: Vec<AttributePhrase>,
    pub ordering: Vec<OrderPhrase>,
    pub limit: Option<LimitPhrase>,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Modifier {
    Prepositional { prep: Prep, object: NounPhrase, span: Span },
    Condition(Condition),
    Adjective { word: TermPhrase, span: Span },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Condition {
    And(Vec<Condition>),
    Or(Vec<Condition>),
    Not(Box<Condition>),
    Compare { subject: Operand, relation: Relation, object: Operand, span: Span },
    Temporal { subject: Option<AttributePhrase>, expr: TemporalExpr, span: Span },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Operand {
    Attribute(AttributePhrase),
    Measure(MeasurePhrase),
    Value(ValueLit),
}

/// A literal value. Numbers keep their canonical text so the AST stays `Eq`.
/// Quoted literals and unknown words both become `Text` (original text, case kept).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ValueLit {
    Number { text: String, span: Span },
    Text { text: String, span: Span },
    Date { date: Date, span: Span },
    Term(TermPhrase),
}

/// An attribute reference; `customer's city` → `[customer, city]`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AttributePhrase {
    pub path: Vec<TermPhrase>,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MeasurePhrase {
    pub func: AggregateFn,
    pub of: Option<AttributePhrase>,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OrderPhrase {
    pub key: Operand,
    pub direction: Option<Direction>,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LimitPhrase {
    pub count: u64,
    pub span: Span,
}

/// Words naming something. `terms` holds every schema candidate for the
/// phrase (sorted; empty for unknown words); semantic analysis picks by context.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TermPhrase {
    pub words: Vec<String>,
    pub terms: Vec<TermRef>,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TemporalExpr {
    Absolute(Date),
    Month { year: i32, month: u8 },
    Year(i32),
    Named(NamedPeriod),
    Relative { amount: u32, unit: TimeUnit, dir: RelDir },
    Range { from: Box<TemporalExpr>, to: Box<TemporalExpr> },
    Before(Box<TemporalExpr>),
    After(Box<TemporalExpr>),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum NamedPeriod {
    Today,
    Yesterday,
    Tomorrow,
    ThisWeek,
    ThisMonth,
    ThisQuarter,
    ThisYear,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum RelDir {
    Last,
    Next,
    Ago,
}
