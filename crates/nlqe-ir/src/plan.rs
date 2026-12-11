//! IR node types. Schema objects are referenced only through opaque ids;
//! all temporal values are absolute.

use nlqe_core::{AggregateFn, CompareOp, Date, DateTime, Direction, EntityId, FieldId, RelationshipId, TextOp, TimeUnit};

/// Distinguishes two scans of the same entity.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct BindingId(pub u32);

/// A value produced by an `Aggregate` or `Project`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ColumnId(pub u32);

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct FieldRef {
    pub binding: BindingId,
    pub field: FieldId,
}

/// A literal. Holds `f64`, so it is `PartialEq` only.
#[derive(Debug, Clone, PartialEq)]
pub enum Value {
    Null,
    Bool(bool),
    Int(i64),
    Float(f64),
    /// Exact decimal, kept as its canonical text.
    Decimal(String),
    String(String),
    Date(Date),
    DateTime(DateTime),
}

#[derive(Debug, Clone, PartialEq)]
pub enum Expr {
    Field(FieldRef),
    Column(ColumnId),
    Literal(Value),
    Compare { op: CompareOp, left: Box<Expr>, right: Box<Expr> },
    And(Vec<Expr>),
    Or(Vec<Expr>),
    Not(Box<Expr>),
    TextMatch { op: TextOp, case_sensitive: bool, input: Box<Expr>, pattern: String },
    InList { input: Box<Expr>, values: Vec<Value> },
    IsNull(Box<Expr>),
    DateTrunc { unit: TimeUnit, input: Box<Expr> },
}

#[derive(Debug, Clone, PartialEq)]
pub struct NamedExpr {
    pub column: ColumnId,
    pub name: String,
    pub expr: Expr,
}

#[derive(Debug, Clone, PartialEq)]
pub struct AggregateExpr {
    pub column: ColumnId,
    pub name: String,
    pub func: AggregateFn,
    /// `None` only for `Count` (count rows).
    pub arg: Option<Expr>,
    pub distinct: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct SortKey {
    pub expr: Expr,
    pub direction: Direction,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum JoinKind {
    Inner,
    LeftOuter,
}

/// A tree of logical operators.
#[derive(Debug, Clone, PartialEq)]
pub enum Plan {
    Scan { entity: EntityId, binding: BindingId },
    Filter { input: Box<Plan>, predicate: Expr },
    Join { left: Box<Plan>, right: Box<Plan>, relationship: RelationshipId, kind: JoinKind },
    Aggregate { input: Box<Plan>, group_by: Vec<NamedExpr>, aggregates: Vec<AggregateExpr> },
    Project { input: Box<Plan>, columns: Vec<NamedExpr> },
    Sort { input: Box<Plan>, keys: Vec<SortKey> },
    Limit { input: Box<Plan>, count: u64, offset: u64 },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OutputColumn {
    pub column: ColumnId,
    pub label: String,
}

/// A complete query. An empty `output` means "whole records".
#[derive(Debug, Clone, PartialEq)]
pub struct QueryIr {
    pub root: Plan,
    pub output: Vec<OutputColumn>,
}
