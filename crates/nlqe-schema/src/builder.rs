//! Deterministic schema construction and validation.

use std::collections::BTreeSet;

use nlqe_core::{Diagnostic, DiagnosticCode, EntityId, FieldId, Outcome, RelationshipId};

use crate::model::{Cardinality, DataType, Entity, Field, KnownValue, Relationship, Schema};

/// Builds a [`Schema`]. Ids are dense and assigned in declaration order;
/// `FieldId`s are global across the schema. Invalid ids passed to any method
/// are reported by [`SchemaBuilder::build`] as `NLQ-S007`.
#[derive(Debug, Default)]
pub struct SchemaBuilder {
    entities: Vec<PendingEntity>,
    fields: Vec<Field>,
    relationships: Vec<Relationship>,
    errors: Vec<Diagnostic>,
}

#[derive(Debug)]
struct PendingEntity {
    entity: Entity,
    identity: Option<FieldId>,
}

impl SchemaBuilder {
    pub fn new() -> Self {
        Self::default()
    }

    fn unknown(&mut self, what: &str, id: u32) {
        self.errors.push(Diagnostic::error(DiagnosticCode::UnknownReference, format!("unknown {what} id {id}")));
    }

    fn entity_mut(&mut self, id: EntityId) -> Option<&mut PendingEntity> {
        if id.index() >= self.entities.len() {
            self.unknown("entity", id.0);
            return None;
        }
        self.entities.get_mut(id.index())
    }

    fn field_mut(&mut self, id: FieldId) -> Option<&mut Field> {
        if id.index() >= self.fields.len() {
            self.unknown("field", id.0);
            return None;
        }
        self.fields.get_mut(id.index())
    }

    pub fn entity(&mut self, name: &str, plural: &str, storage_name: &str) -> EntityId {
        let id = EntityId(self.entities.len() as u32);
        self.entities.push(PendingEntity {
            entity: Entity {
                id,
                name: name.to_string(),
                plural: plural.to_string(),
                synonyms: Vec::new(),
                storage_name: storage_name.to_string(),
                fields: Vec::new(),
                identity: FieldId(0),
                default_display: Vec::new(),
                default_date: None,
            },
            identity: None,
        });
        id
    }

    pub fn entity_synonym(&mut self, entity: EntityId, synonym: &str) {
        if let Some(e) = self.entity_mut(entity) {
            e.entity.synonyms.push(synonym.to_string());
        }
    }

    pub fn field(&mut self, entity: EntityId, name: &str, path: &[&str], data_type: DataType) -> FieldId {
        let id = FieldId(self.fields.len() as u32);
        if let Some(e) = self.entity_mut(entity) {
            e.entity.fields.push(id);
        }
        self.fields.push(Field {
            id,
            entity,
            name: name.to_string(),
            synonyms: Vec::new(),
            path: path.iter().map(|s| s.to_string()).collect(),
            data_type,
            known_values: Vec::new(),
        });
        id
    }

    pub fn field_synonym(&mut self, field: FieldId, synonym: &str) {
        if let Some(f) = self.field_mut(field) {
            f.synonyms.push(synonym.to_string());
        }
    }

    pub fn known_value(&mut self, field: FieldId, phrase: &str, stored: &str, synonyms: &[&str]) {
        if let Some(f) = self.field_mut(field) {
            f.known_values.push(KnownValue {
                phrase: phrase.to_string(),
                synonyms: synonyms.iter().map(|s| s.to_string()).collect(),
                stored: stored.to_string(),
            });
        }
    }

    pub fn identity(&mut self, entity: EntityId, field: FieldId) {
        if field.index() >= self.fields.len() {
            return self.unknown("field", field.0);
        }
        if let Some(e) = self.entity_mut(entity) {
            e.identity = Some(field);
        }
    }

    pub fn default_display(&mut self, entity: EntityId, fields: &[FieldId]) {
        if let Some(f) = fields.iter().find(|f| f.index() >= self.fields.len()) {
            return self.unknown("field", f.0);
        }
        if let Some(e) = self.entity_mut(entity) {
            e.entity.default_display = fields.to_vec();
        }
    }

    pub fn default_date(&mut self, entity: EntityId, field: FieldId) {
        if field.index() >= self.fields.len() {
            return self.unknown("field", field.0);
        }
        if let Some(e) = self.entity_mut(entity) {
            e.entity.default_date = Some(field);
        }
    }

    pub fn relationship(&mut self, name: &str, from: FieldId, to: FieldId, cardinality: Cardinality) -> RelationshipId {
        let id = RelationshipId(self.relationships.len() as u32);
        let owner = |b: &mut Self, f: FieldId| match b.fields.get(f.index()) {
            Some(field) => field.entity,
            None => {
                b.unknown("field", f.0);
                EntityId(u32::MAX)
            }
        };
        let (fe, te) = (owner(self, from), owner(self, to));
        self.relationships.push(Relationship {
            id,
            name: name.to_string(),
            synonyms: Vec::new(),
            from: (fe, from),
            to: (te, to),
            cardinality,
        });
        id
    }

    pub fn relationship_synonym(&mut self, relationship: RelationshipId, synonym: &str) {
        match self.relationships.get_mut(relationship.index()) {
            Some(r) => r.synonyms.push(synonym.to_string()),
            None => self.unknown("relationship", relationship.0),
        }
    }

    /// Validates and builds. The schema is returned only if no error was found.
    pub fn build(self) -> Outcome<Schema> {
        let mut diags = Vec::new();
        if self.entities.is_empty() {
            diags.push(Diagnostic::error(DiagnosticCode::EmptySchema, "the schema has no entities"));
        }
        let mut seen = BTreeSet::new();
        for e in &self.entities {
            let mut names: Vec<String> = vec![e.entity.name.to_lowercase(), e.entity.plural.to_lowercase()];
            names.dedup();
            for n in names {
                if !seen.insert(n.clone()) {
                    diags.push(Diagnostic::error(
                        DiagnosticCode::DuplicateEntityName,
                        format!("entity name '{n}' is used more than once"),
                    ));
                }
            }
        }
        for e in &self.entities {
            let mut names = BTreeSet::new();
            for &f in &e.entity.fields {
                let n = self.fields[f.index()].name.to_lowercase();
                if !names.insert(n.clone()) {
                    diags.push(Diagnostic::error(
                        DiagnosticCode::DuplicateFieldName,
                        format!("entity '{}' has two fields named '{n}'", e.entity.name),
                    ));
                }
            }
        }
        for e in &self.entities {
            if e.identity.is_none() {
                diags.push(Diagnostic::error(
                    DiagnosticCode::MissingIdentity,
                    format!("entity '{}' has no identity field", e.entity.name),
                ));
            }
        }
        let mut rel_names = BTreeSet::new();
        for r in &self.relationships {
            if let (Some(a), Some(b)) = (self.fields.get(r.from.1.index()), self.fields.get(r.to.1.index()))
                && !a.data_type.joinable_with(&b.data_type)
            {
                diags.push(Diagnostic::error(
                    DiagnosticCode::IncompatibleRelationshipTypes,
                    format!("relationship '{}' joins {:?} with {:?}", r.name, a.data_type, b.data_type),
                ));
            }
            if !rel_names.insert(r.name.to_lowercase()) {
                diags.push(Diagnostic::error(
                    DiagnosticCode::DuplicateRelationshipName,
                    format!("relationship name '{}' is used more than once", r.name),
                ));
            }
        }
        diags.extend(self.errors);

        let entities: Vec<Entity> = self
            .entities
            .into_iter()
            .map(|p| Entity { identity: p.identity.unwrap_or(FieldId(0)), ..p.entity })
            .collect();
        let (terms, vocabulary, collisions) = crate::vocabulary::build(&entities, &self.fields, &self.relationships);
        let schema = Schema { entities, fields: self.fields, relationships: self.relationships, terms, vocabulary, collisions };
        Outcome::from_parts(schema, diags)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Cardinality, DataType};
    use nlqe_core::{DiagnosticCode, EntityId, FieldId};

    fn mini() -> SchemaBuilder {
        let mut b = SchemaBuilder::new();
        let p = b.entity("product", "products", "products");
        let id = b.field(p, "id", &["_id"], DataType::Identifier);
        b.identity(p, id);
        b.field(p, "category", &["category"], DataType::String);
        let c = b.entity("category", "categories", "categories");
        let cid = b.field(c, "id", &["_id"], DataType::Identifier);
        b.identity(c, cid);
        b
    }

    #[test]
    fn builds_and_records_collision() {
        let s = mini().build().value.unwrap();
        let col = s.collisions().iter().find(|c| c.phrase == ["category"]).unwrap();
        assert_eq!(col.targets.len(), 2);
        assert!(s.vocabulary().windows(2).all(|w| (&w[0].phrase, w[0].term) <= (&w[1].phrase, w[1].term)));
        assert_eq!(s.entity_by_name("Products").unwrap().name, "product");
    }

    #[test]
    fn case_variant_entities_are_duplicates() {
        let mut b = mini();
        let e = b.entity("Product", "Products", "x");
        let f = b.field(e, "id", &["_id"], DataType::Identifier);
        b.identity(e, f);
        assert_eq!(b.build().diagnostics[0].code, DiagnosticCode::DuplicateEntityName);
    }

    #[test]
    fn duplicate_field_names() {
        let mut b = mini();
        b.field(EntityId(0), "Category", &["cat"], DataType::String);
        assert_eq!(b.build().diagnostics[0].code, DiagnosticCode::DuplicateFieldName);
    }

    #[test]
    fn missing_identity_and_empty() {
        assert_eq!(SchemaBuilder::new().build().diagnostics[0].code, DiagnosticCode::EmptySchema);
        let mut b = SchemaBuilder::new();
        b.entity("x", "xs", "xs");
        assert_eq!(b.build().diagnostics[0].code, DiagnosticCode::MissingIdentity);
    }

    #[test]
    fn unknown_reference() {
        let mut b = mini();
        b.field_synonym(FieldId(99), "x");
        assert_eq!(b.build().diagnostics[0].code, DiagnosticCode::UnknownReference);
    }

    #[test]
    fn relationship_types_must_match() {
        let mut b = mini();
        b.relationship("in", FieldId(1), FieldId(2), Cardinality::ManyToOne);
        assert_eq!(b.build().diagnostics[0].code, DiagnosticCode::IncompatibleRelationshipTypes);
        let mut b = mini();
        let tags = b.field(EntityId(0), "category_ids", &["category_ids"], DataType::Array(Box::new(DataType::Identifier)));
        let r = b.relationship("tagged", tags, FieldId(2), Cardinality::OneToMany);
        b.relationship_synonym(r, "labelled");
        let s = b.build();
        assert!(s.diagnostics.is_empty());
        let s = s.value.unwrap();
        assert_eq!(s.relationship(r).from, (EntityId(0), tags));
        let mut b = mini();
        b.relationship("x", FieldId(0), FieldId(2), Cardinality::OneToOne);
        b.relationship("X", FieldId(0), FieldId(2), Cardinality::OneToOne);
        assert_eq!(b.build().diagnostics[0].code, DiagnosticCode::DuplicateRelationshipName);
    }

    #[test]
    fn nested_path_kept() {
        let mut b = mini();
        let city = b.field(EntityId(0), "city", &["address", "city"], DataType::String);
        assert_eq!(b.build().value.unwrap().field(city).path, ["address", "city"]);
    }

    #[test]
    fn known_values_in_vocabulary() {
        let mut b = mini();
        b.known_value(FieldId(1), "Garden Tools", "garden", &["gardening"]);
        let s = b.build().value.unwrap();
        let t = s.vocabulary().iter().find(|t| t.phrase == ["garden", "tools"]).unwrap();
        assert_eq!(s.term(t.term), Some(&crate::TermTarget::Value { field: FieldId(1), index: 0 }));
        assert!(s.vocabulary().iter().any(|t| t.phrase == ["gardening"]));
    }
}
