//! Shared primitives used by every NLQE stage.

pub mod diagnostic;
pub mod ids;
pub mod outcome;
pub mod span;

pub use diagnostic::{Alternative, Diagnostic, DiagnosticCode, Severity, Stage};
pub use ids::{EntityId, FieldId, RelationshipId, TermRef};
pub use outcome::Outcome;
pub use span::Span;
pub mod time;
pub mod vocab;

pub use time::{Date, DateTime};
pub use vocab::{AggregateFn, CompareOp, Direction, DomainTerm, LogicalOp, Relation, TextOp, TimeUnit};
