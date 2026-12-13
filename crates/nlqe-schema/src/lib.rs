//! Semantic schema model: entities, fields, relationships and their vocabulary.

pub mod builder;
pub mod model;
pub mod sample;
mod vocabulary;

pub use builder::SchemaBuilder;
pub use model::{Cardinality, Collision, DataType, Entity, Field, KnownValue, Relationship, Schema, TermTarget};
pub use sample::sample_schema;
