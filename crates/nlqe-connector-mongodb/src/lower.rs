//! IR → MongoDB aggregation pipeline.

use nlqe_core::{AggregateFn, CompareOp, Diagnostic, DiagnosticCode, Direction, Outcome, TextOp};
use nlqe_ir::{AggregateExpr, Expr, FieldRef, NamedExpr, Plan, QueryIr, Value};
use nlqe_schema::Schema;

use crate::Json;
use crate::json::quote;

/// An aggregation pipeline over one collection.
#[derive(Debug, Clone, PartialEq)]
pub struct MongoPipeline {
    pub collection: String,
    pub stages: Vec<Json>,
}

impl MongoPipeline {
    /// A `db.getCollection(..).aggregate([...])` command, one stage per line.
    pub fn to_mongosh(&self) -> String {
        let stages: Vec<String> = self.stages.iter().map(|s| format!("  {}", s.to_inline())).collect();
        format!("db.getCollection({}).aggregate([\n{}\n])\n", quote(&self.collection), stages.join(",\n"))
    }
}

/// Lowers `ir` to a pipeline. Supports trees with exactly one `Scan` and no `Join`.
pub fn lower(ir: &QueryIr, schema: &Schema) -> Outcome<MongoPipeline> {
    let mut l = Lowerer { schema, collection: None, stages: Vec::new() };
    if let Err(d) = l.plan(&ir.root) {
        return Outcome::fail(vec![d]);
    }
    let root_project_shortcut = match &ir.root {
        Plan::Project { columns, .. } => {
            columns.len() == ir.output.len() && columns.iter().zip(&ir.output).all(|(c, o)| c.column == o.column)
        }
        _ => false,
    };
    if root_project_shortcut {
        if let (Plan::Project { columns, .. }, Some(last)) = (&ir.root, l.stages.last_mut()) {
            let mut pairs = vec![("_id".to_string(), Json::Int(0))];
            for (c, o) in columns.iter().zip(&ir.output) {
                pairs.push((label(&o.label), l_expr(schema, &c.expr)));
            }
            *last = Json::obj(vec![("$project", Json::Object(pairs))]);
        }
    } else if !ir.output.is_empty() {
        let mut pairs = vec![("_id".to_string(), Json::Int(0))];
        for o in &ir.output {
            pairs.push((label(&o.label), Json::str(format!("$c{}", o.column.0))));
        }
        l.stages.push(Json::obj(vec![("$project", Json::Object(pairs))]));
    }
    match l.collection {
        Some(collection) => Outcome::ok(MongoPipeline { collection, stages: l.stages }),
        None => Outcome::fail(vec![Diagnostic::error(DiagnosticCode::UnsupportedPlan, "the plan reads no collection")]),
    }
}

fn label(s: &str) -> String {
    let s = s.replace('.', "_");
    match s.strip_prefix('$') {
        Some(rest) => format!("_{rest}"),
        None => s,
    }
}

struct Lowerer<'a> {
    schema: &'a Schema,
    collection: Option<String>,
    stages: Vec<Json>,
}

fn path(schema: &Schema, f: &FieldRef) -> String {
    schema.field(f.field).path.join(".")
}

/// The document key an expression reads directly, if any.
fn key(schema: &Schema, e: &Expr) -> Option<String> {
    match e {
        Expr::Field(f) => Some(path(schema, f)),
        Expr::Column(c) => Some(format!("c{}", c.0)),
        _ => None,
    }
}

fn value(v: &Value) -> Json {
    match v {
        Value::Null => Json::Null,
        Value::Bool(b) => Json::Bool(*b),
        Value::Int(i) => Json::Int(*i),
        Value::Float(f) => Json::Float(*f),
        Value::Decimal(d) => Json::Shell(format!("NumberDecimal({})", quote(d))),
        Value::String(s) => Json::str(s.clone()),
        Value::Date(d) => Json::Shell(format!("ISODate({})", quote(&d.to_string()))),
        Value::DateTime(d) => Json::Shell(format!("ISODate({})", quote(&d.to_string()))),
    }
}

fn op_name(op: CompareOp) -> &'static str {
    match op {
        CompareOp::Eq => "$eq",
        CompareOp::Ne => "$ne",
        CompareOp::Gt => "$gt",
        CompareOp::Gte => "$gte",
        CompareOp::Lt => "$lt",
        CompareOp::Lte => "$lte",
    }
}

fn regex(op: TextOp, pattern: &str) -> String {
    let mut escaped = String::new();
    for c in pattern.chars() {
        if "\\^$.|?*+()[]{}/".contains(c) {
            escaped.push('\\');
        }
        escaped.push(c);
    }
    match op {
        TextOp::Contains => escaped,
        TextOp::StartsWith => format!("^{escaped}"),
        TextOp::EndsWith => format!("{escaped}$"),
    }
}

/// An aggregation-expression form (`"$path"`, `{ "$gt": [a, b] }`).
fn l_expr(schema: &Schema, e: &Expr) -> Json {
    let x = |e: &Expr| l_expr(schema, e);
    match e {
        Expr::Field(_) | Expr::Column(_) => Json::str(format!("${}", key(schema, e).unwrap_or_default())),
        Expr::Literal(v) => value(v),
        Expr::Compare { op, left, right } => Json::obj(vec![(op_name(*op), Json::Array(vec![x(left), x(right)]))]),
        Expr::And(es) => Json::obj(vec![("$and", Json::Array(es.iter().map(x).collect()))]),
        Expr::Or(es) => Json::obj(vec![("$or", Json::Array(es.iter().map(x).collect()))]),
        Expr::Not(e) => Json::obj(vec![("$not", Json::Array(vec![x(e)]))]),
        Expr::TextMatch { op, case_sensitive, input, pattern } => {
            let mut args = vec![("input", x(input)), ("regex", Json::str(regex(*op, pattern)))];
            if !case_sensitive {
                args.push(("options", Json::str("i")));
            }
            Json::obj(vec![("$regexMatch", Json::obj(args))])
        }
        Expr::InList { input, values } => {
            Json::obj(vec![("$in", Json::Array(vec![x(input), Json::Array(values.iter().map(value).collect())]))])
        }
        Expr::IsNull(e) => Json::obj(vec![("$eq", Json::Array(vec![x(e), Json::Null]))]),
        Expr::DateTrunc { unit, input } => Json::obj(vec![(
            "$dateTrunc",
            Json::obj(vec![("date", x(input)), ("unit", Json::str(format!("{unit:?}").to_lowercase()))]),
        )]),
    }
}

/// A query-filter form for `$match`.
fn m_expr(schema: &Schema, e: &Expr) -> Json {
    let m = |e: &Expr| m_expr(schema, e);
    match e {
        Expr::Compare { op, left, right } => {
            let (k, op, v) = match (key(schema, left), &**right, key(schema, right), &**left) {
                (Some(k), Expr::Literal(v), _, _) => (k, *op, v),
                (_, _, Some(k), Expr::Literal(v)) => (k, op.flipped(), v),
                _ => return Json::obj(vec![("$expr", l_expr(schema, e))]),
            };
            let v = value(v);
            if op == CompareOp::Eq {
                Json::Object(vec![(k, v)])
            } else {
                Json::Object(vec![(k, Json::obj(vec![(op_name(op), v)]))])
            }
        }
        Expr::And(es) => Json::obj(vec![("$and", Json::Array(es.iter().map(m).collect()))]),
        Expr::Or(es) => Json::obj(vec![("$or", Json::Array(es.iter().map(m).collect()))]),
        Expr::Not(e) => Json::obj(vec![("$nor", Json::Array(vec![m(e)]))]),
        Expr::TextMatch { op, case_sensitive, input, pattern } if key(schema, input).is_some() => {
            let mut cond = vec![("$regex", Json::str(regex(*op, pattern)))];
            if !case_sensitive {
                cond.push(("$options", Json::str("i")));
            }
            Json::Object(vec![(key(schema, input).unwrap_or_default(), Json::obj(cond))])
        }
        Expr::InList { input, values } if key(schema, input).is_some() => Json::Object(vec![(
            key(schema, input).unwrap_or_default(),
            Json::obj(vec![("$in", Json::Array(values.iter().map(value).collect()))]),
        )]),
        Expr::IsNull(input) if key(schema, input).is_some() => {
            Json::Object(vec![(key(schema, input).unwrap_or_default(), Json::Null)])
        }
        other => Json::obj(vec![("$expr", l_expr(schema, other))]),
    }
}

fn accumulator(schema: &Schema, a: &AggregateExpr) -> Json {
    match (&a.func, &a.arg) {
        (AggregateFn::Count, None) => Json::obj(vec![("$sum", Json::Int(1))]),
        (AggregateFn::Count, Some(arg)) => Json::obj(vec![(
            "$sum",
            Json::obj(vec![(
                "$cond",
                Json::Array(vec![
                    Json::obj(vec![("$ne", Json::Array(vec![l_expr(schema, arg), Json::Null]))]),
                    Json::Int(1),
                    Json::Int(0),
                ]),
            )]),
        )]),
        (f, arg) => {
            let name = match f {
                AggregateFn::Sum => "$sum",
                AggregateFn::Avg => "$avg",
                AggregateFn::Min => "$min",
                _ => "$max",
            };
            Json::obj(vec![(name, arg.as_ref().map_or(Json::Null, |e| l_expr(schema, e)))])
        }
    }
}

fn columns(schema: &Schema, cols: &[NamedExpr]) -> Vec<(String, Json)> {
    cols.iter().map(|c| (format!("c{}", c.column.0), l_expr(schema, &c.expr))).collect()
}

impl Lowerer<'_> {
    fn plan(&mut self, p: &Plan) -> Result<(), Diagnostic> {
        let s = self.schema;
        match p {
            Plan::Scan { entity, .. } => {
                if self.collection.is_some() {
                    return Err(Diagnostic::error(DiagnosticCode::UnsupportedPlan, "reading more than one collection is not supported yet"));
                }
                self.collection = Some(s.entity(*entity).storage_name.clone());
            }
            Plan::Join { .. } => {
                return Err(Diagnostic::error(DiagnosticCode::UnsupportedPlan, "joins are not supported by the MongoDB backend yet"));
            }
            Plan::Filter { input, predicate } => {
                self.plan(input)?;
                self.stages.push(Json::obj(vec![("$match", m_expr(s, predicate))]));
            }
            Plan::Sort { input, keys } => {
                self.plan(input)?;
                let mut pairs = Vec::new();
                for k in keys {
                    let Some(name) = key(s, &k.expr) else {
                        return Err(Diagnostic::error(DiagnosticCode::UnsupportedPlan, "sorting by a computed value is not supported yet"));
                    };
                    pairs.push((name, Json::Int(if k.direction == Direction::Asc { 1 } else { -1 })));
                }
                self.stages.push(Json::obj(vec![("$sort", Json::Object(pairs))]));
            }
            Plan::Limit { input, count, offset } => {
                self.plan(input)?;
                if *offset > 0 {
                    self.stages.push(Json::obj(vec![("$skip", Json::Int(*offset as i64))]));
                }
                self.stages.push(Json::obj(vec![("$limit", Json::Int(*count as i64))]));
            }
            Plan::Aggregate { input, group_by, aggregates } => {
                self.plan(input)?;
                let id = if group_by.is_empty() { Json::Null } else { Json::Object(columns(s, group_by)) };
                let mut group = vec![("_id".to_string(), id)];
                let mut project = vec![("_id".to_string(), Json::Int(0))];
                for g in group_by {
                    project.push((format!("c{}", g.column.0), Json::str(format!("$_id.c{}", g.column.0))));
                }
                for a in aggregates {
                    group.push((format!("c{}", a.column.0), accumulator(s, a)));
                    project.push((format!("c{}", a.column.0), Json::Int(1)));
                }
                if group_by.is_empty() {
                    // `$group` emits nothing for empty input; wrap it so a global
                    // aggregate always yields one row (count/sum 0, others null).
                    let facet = Json::obj(vec![("g", Json::Array(vec![Json::obj(vec![("$group", Json::Object(group))])]))]);
                    self.stages.push(Json::obj(vec![("$facet", facet)]));
                    let cols = aggregates
                        .iter()
                        .map(|a| {
                            let empty = if matches!(a.func, AggregateFn::Count | AggregateFn::Sum) { Json::Int(0) } else { Json::Null };
                            let first = Json::obj(vec![(
                                "$arrayElemAt",
                                Json::Array(vec![Json::str(format!("$g.c{}", a.column.0)), Json::Int(0)]),
                            )]);
                            (format!("c{}", a.column.0), Json::obj(vec![("$ifNull", Json::Array(vec![first, empty]))]))
                        })
                        .collect();
                    self.stages.push(Json::obj(vec![("$project", Json::Object(cols))]));
                } else {
                    self.stages.push(Json::obj(vec![("$group", Json::Object(group))]));
                    self.stages.push(Json::obj(vec![("$project", Json::Object(project))]));
                }
            }
            Plan::Project { input, columns: cols } => {
                self.plan(input)?;
                let mut pairs = vec![("_id".to_string(), Json::Int(0))];
                pairs.extend(columns(s, cols));
                self.stages.push(Json::obj(vec![("$project", Json::Object(pairs))]));
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use nlqe_core::{AggregateFn, CompareOp, DiagnosticCode, Direction, EntityId, FieldId, RelationshipId, TextOp};
    use nlqe_ir::*;
    use nlqe_schema::{Schema, sample_schema};

    fn s() -> Schema {
        sample_schema()
    }
    fn f(schema: &Schema, entity: &str, name: &str) -> Expr {
        let e = schema.entity_by_name(entity).unwrap().id;
        Expr::Field(FieldRef { binding: BindingId(0), field: schema.field_by_name(e, name).unwrap().id })
    }
    fn scan(schema: &Schema, entity: &str) -> Box<Plan> {
        Box::new(Plan::Scan { entity: schema.entity_by_name(entity).unwrap().id, binding: BindingId(0) })
    }
    fn lit(v: Value) -> Box<Expr> {
        Box::new(Expr::Literal(v))
    }
    fn cmp(op: CompareOp, l: Expr, r: Value) -> Expr {
        Expr::Compare { op, left: Box::new(l), right: lit(r) }
    }
    fn filter(schema: &Schema, entity: &str, p: Expr) -> QueryIr {
        QueryIr { root: Plan::Filter { input: scan(schema, entity), predicate: p }, output: vec![] }
    }
    fn mongosh(ir: &QueryIr) -> String {
        let out = lower(ir, &s());
        out.value.unwrap_or_else(|| panic!("{:?}", out.diagnostics)).to_mongosh()
    }

    fn list_ir() -> QueryIr {
        let s = s();
        let names = ["number", "customer name", "amount", "status"];
        let columns: Vec<NamedExpr> = names
            .iter()
            .enumerate()
            .map(|(i, n)| NamedExpr { column: ColumnId(i as u32), name: n.to_string(), expr: f(&s, "order", n) })
            .collect();
        let output = columns.iter().map(|c| OutputColumn { column: c.column, label: c.name.clone() }).collect();
        let pred = Expr::And(vec![
            cmp(CompareOp::Gt, f(&s, "order", "amount"), Value::Decimal("100".into())),
            cmp(CompareOp::Eq, f(&s, "order", "status"), Value::String("cancelled".into())),
        ]);
        QueryIr {
            root: Plan::Project {
                columns,
                input: Box::new(Plan::Limit {
                    count: 5,
                    offset: 0,
                    input: Box::new(Plan::Sort {
                        keys: vec![SortKey { expr: f(&s, "order", "amount"), direction: Direction::Desc }],
                        input: Box::new(Plan::Filter { input: scan(&s, "order"), predicate: pred }),
                    }),
                }),
            },
            output,
        }
    }

    fn count_ir() -> QueryIr {
        let s = s();
        let agg = AggregateExpr { column: ColumnId(0), name: "count".into(), func: AggregateFn::Count, arg: None, distinct: false };
        QueryIr {
            root: Plan::Aggregate {
                input: Box::new(Plan::Filter {
                    input: scan(&s, "order"),
                    predicate: cmp(CompareOp::Eq, f(&s, "order", "status"), Value::String("cancelled".into())),
                }),
                group_by: vec![],
                aggregates: vec![agg],
            },
            output: vec![OutputColumn { column: ColumnId(0), label: "count".into() }],
        }
    }

    #[test]
    fn list_query_pipeline() {
        assert_eq!(
            mongosh(&list_ir()),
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
    fn count_pipeline() {
        assert_eq!(
            mongosh(&count_ir()),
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
    fn grouped_aggregate_and_having() {
        let s = s();
        let ir = QueryIr {
            root: Plan::Filter {
                predicate: cmp(CompareOp::Gte, Expr::Column(ColumnId(1)), Value::Int(2)),
                input: Box::new(Plan::Aggregate {
                    input: scan(&s, "order"),
                    group_by: vec![NamedExpr { column: ColumnId(0), name: "status".into(), expr: f(&s, "order", "status") }],
                    aggregates: vec![AggregateExpr {
                        column: ColumnId(1),
                        name: "avg".into(),
                        func: AggregateFn::Avg,
                        arg: Some(f(&s, "order", "amount")),
                        distinct: false,
                    }],
                }),
            },
            output: vec![OutputColumn { column: ColumnId(0), label: "status".into() }, OutputColumn { column: ColumnId(1), label: "avg.amount".into() }],
        };
        let out = mongosh(&ir);
        assert!(out.contains(r#"{ "$group": { "_id": { "c0": "$status" }, "c1": { "$avg": "$amount" } } }"#), "{out}");
        assert!(out.contains(r#"{ "$project": { "_id": 0, "c0": "$_id.c0", "c1": 1 } }"#), "{out}");
        assert!(out.contains(r#"{ "$match": { "c1": { "$gte": 2 } } }"#), "{out}");
        assert!(out.contains(r#"{ "$project": { "_id": 0, "status": "$c0", "avg_amount": "$c1" } }"#), "{out}");
    }

    #[test]
    fn not_and_or() {
        let s = s();
        let p = Expr::Not(Box::new(Expr::Or(vec![
            cmp(CompareOp::Lt, f(&s, "order", "quantity"), Value::Int(2)),
            Expr::Compare { op: CompareOp::Gt, left: lit(Value::Int(9)), right: Box::new(f(&s, "order", "quantity")) },
        ])));
        assert!(mongosh(&filter(&s, "order", p))
            .contains(r#"{ "$match": { "$nor": [{ "$or": [{ "quantity": { "$lt": 2 } }, { "quantity": { "$lt": 9 } }] }] } }"#));
    }

    #[test]
    fn text_match_escapes() {
        let s = s();
        let m = |op, cs| Expr::TextMatch { op, case_sensitive: cs, input: Box::new(f(&s, "order", "number")), pattern: "a.b(".into() };
        let out = mongosh(&filter(&s, "order", Expr::And(vec![m(TextOp::Contains, false), m(TextOp::StartsWith, true), m(TextOp::EndsWith, false)])));
        assert!(out.contains(r#"{ "number": { "$regex": "a\\.b\\(", "$options": "i" } }"#), "{out}");
        assert!(out.contains(r#"{ "number": { "$regex": "^a\\.b\\(" } }"#), "{out}");
        assert!(out.contains(r#"{ "number": { "$regex": "a\\.b\\($", "$options": "i" } }"#), "{out}");
    }

    #[test]
    fn string_escaping_and_values() {
        let s = s();
        let out = mongosh(&filter(&s, "order", cmp(CompareOp::Eq, f(&s, "order", "number"), Value::String("say \"hi\"\\".into()))));
        assert!(out.contains(r#"{ "number": "say \"hi\"\\" }"#), "{out}");
        let d = nlqe_core::Date::new(2026, 1, 31).unwrap();
        let out = mongosh(&filter(&s, "order", Expr::InList { input: Box::new(f(&s, "order", "status")), values: vec![Value::Date(d), Value::Null, Value::Float(1.5), Value::Bool(false)] }));
        assert!(out.contains(r#"{ "status": { "$in": [ISODate("2026-01-31"), null, 1.5, false] } }"#), "{out}");
        assert!(mongosh(&filter(&s, "order", Expr::IsNull(Box::new(f(&s, "order", "city"))))).contains(r#"{ "shipping.city": null }"#));
    }

    #[test]
    fn field_to_field_uses_expr() {
        let s = s();
        let p = Expr::Compare { op: CompareOp::Gt, left: Box::new(f(&s, "order", "amount")), right: Box::new(f(&s, "order", "quantity")) };
        assert!(mongosh(&filter(&s, "order", p)).contains(r#"{ "$match": { "$expr": { "$gt": ["$amount", "$quantity"] } } }"#));
    }

    #[test]
    fn nested_path() {
        let s = s();
        let out = mongosh(&filter(&s, "customer", cmp(CompareOp::Eq, f(&s, "customer", "city"), Value::String("São Paulo".into()))));
        assert!(out.starts_with("db.getCollection(\"customers\")"));
        assert!(out.contains(r#"{ "$match": { "address.city": "São Paulo" } }"#), "{out}");
    }

    #[test]
    fn join_unsupported() {
        let s = s();
        let ir = QueryIr {
            root: Plan::Join {
                left: scan(&s, "order"),
                right: Box::new(Plan::Scan { entity: EntityId(0), binding: BindingId(1) }),
                relationship: RelationshipId(0),
                kind: JoinKind::Inner,
            },
            output: vec![],
        };
        assert_eq!(lower(&ir, &s).diagnostics[0].code, DiagnosticCode::UnsupportedPlan);
        let _ = FieldId(0);
    }
}
