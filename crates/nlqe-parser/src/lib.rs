//! Grammar representation, AST model and parser.

pub mod grammar;

pub use grammar::{AstAction, CategoryPattern, Grammar, GrammarBuilder, NonTerminalId, Production, ProductionId, Symbol};
