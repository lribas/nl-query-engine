//! A small sample schema (customers and orders) used by tests and the CLI.

use crate::{DataType as T, Schema, SchemaBuilder};

/// Customers and orders, as documents with nested fields.
pub fn sample_schema() -> Schema {
    let mut b = SchemaBuilder::new();

    let customer = b.entity("customer", "customers", "customers");
    let id = b.field(customer, "id", &["_id"], T::Identifier);
    b.identity(customer, id);
    let name = b.field(customer, "name", &["name"], T::String);
    let city = b.field(customer, "city", &["address", "city"], T::String);
    b.field(customer, "age", &["age"], T::Integer);
    b.default_display(customer, &[name, city]);

    let order = b.entity("order", "orders", "orders");
    let id = b.field(order, "id", &["_id"], T::Identifier);
    b.identity(order, id);
    let number = b.field(order, "number", &["number"], T::String);
    let customer_name = b.field(order, "customer name", &["customer", "name"], T::String);
    b.field_synonym(customer_name, "client");
    let amount = b.field(order, "amount", &["amount"], T::Decimal);
    b.field_synonym(amount, "value");
    b.field_synonym(amount, "price");
    let status = b.field(order, "status", &["status"], T::String);
    b.known_value(status, "pending", "pending", &[]);
    b.known_value(status, "shipped", "shipped", &[]);
    b.known_value(status, "cancelled", "cancelled", &["canceled"]);
    let quantity = b.field(order, "quantity", &["quantity"], T::Integer);
    b.field_synonym(quantity, "units");
    b.field(order, "city", &["shipping", "city"], T::String);
    b.default_display(order, &[number, customer_name, amount, status]);

    let out = b.build();
    match out.value {
        Some(s) => s,
        None => panic!("sample schema is invalid: {:?}", out.diagnostics),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sample_builds_cleanly() {
        let s = sample_schema();
        assert!(s.collisions().iter().any(|c| c.phrase == ["city"]));
        assert_eq!(s.entity_by_name("orders").unwrap().storage_name, "orders");
    }
}
