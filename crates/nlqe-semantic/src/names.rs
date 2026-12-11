//! Schema-backed names for the IR printer.

use nlqe_core::{EntityId, FieldId, RelationshipId};
use nlqe_ir::NameResolver;
use nlqe_schema::Schema;

pub struct SchemaNames<'a>(pub &'a Schema);

impl NameResolver for SchemaNames<'_> {
    fn entity(&self, id: EntityId) -> String {
        self.0.entity(id).name.clone()
    }
    fn field(&self, id: FieldId) -> String {
        self.0.field(id).name.clone()
    }
    fn relationship(&self, id: RelationshipId) -> String {
        self.0.relationship(id).name.clone()
    }
}
