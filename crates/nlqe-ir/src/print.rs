//! Stable textual form of the IR.

use nlqe_core::{Direction, EntityId, FieldId, RelationshipId, TextOp};

use crate::{BindingId, Expr, JoinKind, Plan, QueryIr, Value};

/// Supplies human names for schema ids when printing.
pub trait NameResolver {
    fn entity(&self, id: EntityId) -> String;
    fn field(&self, id: FieldId) -> String;
    fn relationship(&self, id: RelationshipId) -> String;
}

/// Prints raw ids: `e0`, `f3`, `r1`.
pub struct RawNames;

impl NameResolver for RawNames {
    fn entity(&self, id: EntityId) -> String {
        format!("e{}", id.0)
    }
    fn field(&self, id: FieldId) -> String {
        format!("f{}", id.0)
    }
    fn relationship(&self, id: RelationshipId) -> String {
        format!("r{}", id.0)
    }
}

/// Prints the plan tree (two spaces per level), then the output columns.
pub fn print_ir(ir: &QueryIr, names: &dyn NameResolver) -> String {
    let mut out = String::new();
    plan(&mut out, 0, &ir.root, names);
    if !ir.output.is_empty() {
        let cols: Vec<String> = ir.output.iter().map(|o| format!("c{} as {}", o.column.0, quote(&o.label))).collect();
        out.push_str(&format!("Output {}\n", cols.join(", ")));
    }
    out
}

fn quote(s: &str) -> String {
    format!("\"{}\"", s.replace('\\', "\\\\").replace('"', "\\\""))
}

fn dir(d: Direction) -> &'static str {
    match d {
        Direction::Asc => "asc",
        Direction::Desc => "desc",
    }
}

fn plan(out: &mut String, depth: usize, p: &Plan, n: &dyn NameResolver) {
    let e = |x: &Expr| print_expr(x, n);
    let line = match p {
        Plan::Scan { entity, binding } => format!("Scan {} as b{}", n.entity(*entity), binding.0),
        Plan::Filter { predicate, .. } => format!("Filter {}", e(predicate)),
        Plan::Join { relationship, kind, .. } => {
            let k = if *kind == JoinKind::Inner { "inner" } else { "left" };
            format!("Join {k} via {}", n.relationship(*relationship))
        }
        Plan::Aggregate { group_by, aggregates, .. } => {
            let g: Vec<String> = group_by.iter().map(|g| format!("c{}: {}", g.column.0, e(&g.expr))).collect();
            let a: Vec<String> = aggregates
                .iter()
                .map(|a| {
                    let arg = match &a.arg {
                        None => "*".to_string(),
                        Some(x) if a.distinct => format!("distinct {}", e(x)),
                        Some(x) => e(x),
                    };
                    format!("c{}: {}({arg})", a.column.0, a.func.name())
                })
                .collect();
            format!("Aggregate group=[{}] aggs=[{}]", g.join(", "), a.join(", "))
        }
        Plan::Project { columns, .. } => {
            let c: Vec<String> = columns.iter().map(|c| format!("c{}: {}", c.column.0, e(&c.expr))).collect();
            format!("Project [{}]", c.join(", "))
        }
        Plan::Sort { keys, .. } => {
            let k: Vec<String> = keys.iter().map(|k| format!("{} {}", e(&k.expr), dir(k.direction))).collect();
            format!("Sort [{}]", k.join(", "))
        }
        Plan::Limit { count, offset, .. } if *offset > 0 => format!("Limit {count} offset {offset}"),
        Plan::Limit { count, .. } => format!("Limit {count}"),
    };
    out.push_str(&"  ".repeat(depth));
    out.push_str(&line);
    out.push('\n');
    match p {
        Plan::Scan { .. } => {}
        Plan::Join { left, right, .. } => {
            plan(out, depth + 1, left, n);
            plan(out, depth + 1, right, n);
        }
        Plan::Filter { input, .. }
        | Plan::Aggregate { input, .. }
        | Plan::Project { input, .. }
        | Plan::Sort { input, .. }
        | Plan::Limit { input, .. } => plan(out, depth + 1, input, n),
    }
}

fn value(v: &Value) -> String {
    match v {
        Value::Null => "null".into(),
        Value::Bool(b) => b.to_string(),
        Value::Int(i) => i.to_string(),
        Value::Float(f) => f.to_string(),
        Value::Decimal(d) => d.clone(),
        Value::String(s) => quote(s),
        Value::Date(d) => d.to_string(),
        Value::DateTime(d) => d.to_string(),
    }
}

/// Prints one expression.
pub fn print_expr(e: &Expr, n: &dyn NameResolver) -> String {
    let p = |x: &Expr| print_expr(x, n);
    match e {
        Expr::Field(f) => format!("{}.{}", binding(f.binding), n.field(f.field)),
        Expr::Column(c) => format!("c{}", c.0),
        Expr::Literal(v) => value(v),
        Expr::Compare { op, left, right } => format!("({} {} {})", p(left), op.symbol(), p(right)),
        Expr::And(es) => format!("({})", es.iter().map(p).collect::<Vec<_>>().join(" and ")),
        Expr::Or(es) => format!("({})", es.iter().map(p).collect::<Vec<_>>().join(" or ")),
        Expr::Not(x) => format!("not {}", p(x)),
        Expr::TextMatch { op, case_sensitive, input, pattern } => {
            let name = match op {
                TextOp::Contains => "contains",
                TextOp::StartsWith => "starts_with",
                TextOp::EndsWith => "ends_with",
            };
            let flag = if *case_sensitive { "" } else { "/i" };
            format!("{name}({}, {}){flag}", p(input), quote(pattern))
        }
        Expr::InList { input, values } => {
            format!("{} in [{}]", p(input), values.iter().map(value).collect::<Vec<_>>().join(", "))
        }
        Expr::IsNull(x) => format!("{} is null", p(x)),
        Expr::DateTrunc { unit, input } => format!("trunc({}, {})", format!("{unit:?}").to_lowercase(), p(input)),
    }
}

fn binding(b: BindingId) -> String {
    format!("b{}", b.0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::validate::tests::q3;
    use crate::*;
    use nlqe_core::{CompareOp, Date, EntityId, FieldId, TextOp, TimeUnit};

    #[test]
    fn q3_printed() {
        assert_eq!(
            print_ir(&q3(), &RawNames),
            "Limit 5
  Sort [c1 desc]
    Aggregate group=[c0: b1.f6] aggs=[c1: sum(b0.f9)]
      Join inner via r0
        Scan e1 as b0
        Scan e2 as b1
Output c0 as \"product\", c1 as \"total sales\"
"
        );
    }

    #[test]
    fn filter_expressions_printed() {
        let f = |n| Box::new(Expr::Field(FieldRef { binding: BindingId(0), field: FieldId(n) }));
        let pred = Expr::And(vec![
            Expr::Compare { op: CompareOp::Gt, left: f(3), right: Box::new(Expr::Literal(Value::Int(100))) },
            Expr::Not(Box::new(Expr::Compare { op: CompareOp::Eq, left: f(4), right: Box::new(Expr::Literal(Value::String("cancelled".into()))) })),
        ]);
        let ir = QueryIr { root: Plan::Filter { input: Box::new(Plan::Scan { entity: EntityId(0), binding: BindingId(0) }), predicate: pred }, output: vec![] };
        assert_eq!(print_ir(&ir, &RawNames), "Filter ((b0.f3 > 100) and not (b0.f4 = \"cancelled\"))\n  Scan e0 as b0\n");
    }

    #[test]
    fn other_expressions_printed() {
        let f = || Box::new(Expr::Field(FieldRef { binding: BindingId(0), field: FieldId(1) }));
        let e = Expr::Or(vec![
            Expr::TextMatch { op: TextOp::StartsWith, case_sensitive: false, input: f(), pattern: "A\"b".into() },
            Expr::InList { input: f(), values: vec![Value::Decimal("1.5".into()), Value::Date(Date::new(2026, 1, 31).unwrap()), Value::Null] },
            Expr::IsNull(f()),
            Expr::Compare { op: CompareOp::Lte, left: Box::new(Expr::DateTrunc { unit: TimeUnit::Month, input: f() }), right: Box::new(Expr::Column(ColumnId(2))) },
        ]);
        assert_eq!(
            print_expr(&e, &RawNames),
            "(starts_with(b0.f1, \"A\\\"b\")/i or b0.f1 in [1.5, 2026-01-31, null] or b0.f1 is null or (trunc(month, b0.f1) <= c2))"
        );
    }
}
