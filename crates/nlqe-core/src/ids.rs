//! Opaque identifiers shared between schema, lexer and IR.

macro_rules! id {
    ($(#[$m:meta])* $name:ident) => {
        $(#[$m])*
        #[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
        pub struct $name(pub u32);

        impl $name {
            pub fn index(self) -> usize {
                self.0 as usize
            }
        }
    };
}

id!(/// An entity (collection/table) of a schema.
    EntityId);
id!(/// A field of an entity; unique across the whole schema.
    FieldId);
id!(/// A relationship between two entities.
    RelationshipId);
id!(/// A domain vocabulary entry, opaque to the lexer and parser.
    TermRef);
