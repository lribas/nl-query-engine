//! MongoDB backend. This step only lowers IR to an aggregation pipeline and
//! prints it as a `mongosh` command; executing it comes later.

pub mod json;
pub mod lower;

pub use json::Json;
pub use lower::{MongoPipeline, lower};
