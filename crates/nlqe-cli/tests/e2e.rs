use nlqe_cli::{Section, render, run};
use nlqe_core::{DateTime, DiagnosticCode};
use nlqe_schema::sample_schema;
use nlqe_semantic::AnalysisContext;

fn ctx() -> AnalysisContext {
    AnalysisContext { now: DateTime::from_unix_seconds(1_765_411_200), utc_offset_minutes: 0 }
}
fn pipe(q: &str) -> String {
    let r = run(q, &sample_schema(), &ctx());
    r.pipeline.unwrap_or_else(|| panic!("{:?}", r.diagnostics)).to_mongosh()
}

#[test]
fn list_end_to_end() {
    assert_eq!(
        pipe("show all orders with amount over 100 and status \"cancelled\" sorted by amount desc limit 5"),
        r#"db.getCollection("orders").aggregate([
  { "$match": { "$and": [{ "amount": { "$gt": NumberDecimal("100") } }, { "status": "cancelled" }] } },
  { "$sort": { "amount": -1 } },
  { "$limit": 5 },
  { "$project": { "_id": 0, "number": "$number", "customer name": "$customer.name", "amount": "$amount", "status": "$status" } }
])
"#
    );
}

#[test]
fn count_end_to_end() {
    assert_eq!(
        pipe("How many orders where status is cancelled?"),
        r#"db.getCollection("orders").aggregate([
  { "$match": { "status": "cancelled" } },
  { "$facet": { "g": [{ "$group": { "_id": null, "c0": { "$sum": 1 } } }] } },
  { "$project": { "c0": { "$ifNull": [{ "$arrayElemAt": ["$g.c0", 0] }, 0] } } },
  { "$project": { "_id": 0, "count": "$c0" } }
])
"#
    );
}

#[test]
fn non_ascii_value_survives() {
    assert!(pipe("show customers with city \"São Paulo\"").contains(r#"{ "$match": { "address.city": "São Paulo" } }"#));
}

#[test]
fn errors_stop_cleanly() {
    let r = run("", &sample_schema(), &ctx());
    assert!(r.pipeline.is_none());
    assert_eq!(r.diagnostics[0].code, DiagnosticCode::EmptyQuery);
    assert_eq!(run("show oders", &sample_schema(), &ctx()).diagnostics[0].code, DiagnosticCode::UnknownEntity);
    let r = run("show orders named \"x", &sample_schema(), &ctx());
    assert_eq!(r.diagnostics[0].code, DiagnosticCode::UnterminatedQuote);
    assert!(r.ast.is_none());
}

#[test]
fn render_has_all_sections() {
    let r = run("show orders", &sample_schema(), &ctx());
    let out = render(&r, &[Section::Tokens, Section::Ast, Section::Ir, Section::Mongo], &sample_schema());
    for h in ["== tokens ==", "== ast ==", "== ir ==", "== mongodb =="] {
        assert!(out.contains(h), "{out}");
    }
    assert!(out.contains(" 0  show  Command/1\n"), "{out}");
    let only = render(&r, &[Section::Mongo], &sample_schema());
    assert!(only.starts_with("== mongodb ==\n"));
}
