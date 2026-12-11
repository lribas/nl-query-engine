//! Schema data types. Document-aware (nested paths, arrays) and vendor-neutral
//! except for each entity's `storage_name`.

use nlqe_core::{DomainTerm, EntityId, FieldId, RelationshipId, TermRef};

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum DataType {
    String,
    Integer,
    Float,
    Decimal,
    Boolean,
    Date,
    DateTime,
    Identifier,
    Array(Box<DataType>),
}

impl DataType {
    /// Equal types, or an array and its element type (either way round).
    pub fn joinable_with(&self, other: &DataType) -> bool {
        let elem = |t: &DataType| match t {
            DataType::Array(e) => (**e).clone(),
            t => t.clone(),
        };
        elem(self) == elem(other)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Cardinality {
    OneToOne,
    ManyToOne,
    OneToMany,
}

/// A named value of a field: `cancelled` → status = "cancelled".
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KnownValue {
    pub phrase: String,
    pub synonyms: Vec<String>,
    pub stored: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Field {
    pub id: FieldId,
    pub entity: EntityId,
    pub name: String,
    pub synonyms: Vec<String>,
    /// Path inside the stored document, e.g. `["address", "city"]`.
    pub path: Vec<String>,
    pub data_type: DataType,
    pub known_values: Vec<KnownValue>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entity {
    pub id: EntityId,
    pub name: String,
    pub plural: String,
    pub synonyms: Vec<String>,
    /// Collection or table name.
    pub storage_name: String,
    pub fields: Vec<FieldId>,
    pub identity: FieldId,
    /// What "show <entities>" projects.
    pub default_display: Vec<FieldId>,
    /// The date field used for "placed last month"-style questions.
    pub default_date: Option<FieldId>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Relationship {
    pub id: RelationshipId,
    pub name: String,
    pub synonyms: Vec<String>,
    pub from: (EntityId, FieldId),
    pub to: (EntityId, FieldId),
    pub cardinality: Cardinality,
}

/// What a vocabulary term names.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum TermTarget {
    Entity(EntityId),
    Field(FieldId),
    Relationship(RelationshipId),
    Value { field: FieldId, index: usize },
}

/// A phrase that names more than one schema object.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Collision {
    pub phrase: Vec<String>,
    pub targets: Vec<TermRef>,
}

/// A validated schema. Build it with [`crate::SchemaBuilder`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Schema {
    pub(crate) entities: Vec<Entity>,
    pub(crate) fields: Vec<Field>,
    pub(crate) relationships: Vec<Relationship>,
    pub(crate) terms: Vec<TermTarget>,
    pub(crate) vocabulary: Vec<DomainTerm>,
    pub(crate) collisions: Vec<Collision>,
}

impl Schema {
    pub fn entities(&self) -> &[Entity] {
        &self.entities
    }

    pub fn entity(&self, id: EntityId) -> &Entity {
        &self.entities[id.index()]
    }

    /// Matches an entity's name or plural, case-insensitively.
    pub fn entity_by_name(&self, name: &str) -> Option<&Entity> {
        let n = name.to_lowercase();
        self.entities.iter().find(|e| e.name.to_lowercase() == n || e.plural.to_lowercase() == n)
    }

    pub fn fields(&self) -> &[Field] {
        &self.fields
    }

    pub fn field(&self, id: FieldId) -> &Field {
        &self.fields[id.index()]
    }

    /// The field of `entity` named `name` (case-insensitive).
    pub fn field_by_name(&self, entity: EntityId, name: &str) -> Option<&Field> {
        let n = name.to_lowercase();
        self.entity(entity).fields.iter().map(|&f| self.field(f)).find(|f| f.name.to_lowercase() == n)
    }

    pub fn relationships(&self) -> &[Relationship] {
        &self.relationships
    }

    pub fn relationship(&self, id: RelationshipId) -> &Relationship {
        &self.relationships[id.index()]
    }

    /// Every phrase naming a schema object, sorted by `(phrase, term)`.
    pub fn vocabulary(&self) -> &[DomainTerm] {
        &self.vocabulary
    }

    pub fn term(&self, t: TermRef) -> Option<&TermTarget> {
        self.terms.get(t.index())
    }

    /// Phrases naming more than one object, sorted by phrase.
    pub fn collisions(&self) -> &[Collision] {
        &self.collisions
    }
}
