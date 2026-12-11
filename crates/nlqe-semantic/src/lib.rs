//! Semantic analysis: resolves the grammatical AST against a schema and
//! produces the vendor-neutral Query IR.
//!
//! Contract: when a phrase or structure admits more than one interpretation
//! (two entities or fields match a phrase, two join paths exist, …), analysis
//! reports a diagnostic carrying every alternative. It never picks one by
//! preference order.

pub mod analyze;
pub mod names;
pub mod suggest;

pub use analyze::{Analysis, AnalysisContext, IrNodePath, analyze};
pub use names::SchemaNames;
pub use suggest::suggest;
