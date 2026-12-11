//! Runs the whole NLQE pipeline and renders every stage.

pub mod report;

pub use report::{Report, Section, render, run};
