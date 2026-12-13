//! Structural validation (no schema needed).

use std::collections::BTreeSet;

use nlqe_core::{AggregateFn, Diagnostic, DiagnosticCode};

use crate::{BindingId, ColumnId, Expr, Plan, QueryIr};

/// Structural checks: every reference is in scope, ids are unique, limits are
/// positive. Type checks against the schema belong to the planner.
pub fn validate(ir: &QueryIr) -> Vec<Diagnostic> {
    let mut v = Validator::default();
    let scope = v.plan(&ir.root);
    for o in &ir.output {
        if !scope.columns.contains(&o.column) {
            v.err(DiagnosticCode::UnknownColumn, format!("output refers to column c{} which is not in scope", o.column.0));
        }
    }
    v.diags
}

#[derive(Default, Clone)]
struct Scope {
    bindings: BTreeSet<BindingId>,
    columns: BTreeSet<ColumnId>,
}

#[derive(Default)]
struct Validator {
    diags: Vec<Diagnostic>,
    defined_columns: BTreeSet<ColumnId>,
    scanned: BTreeSet<BindingId>,
}

impl Validator {
    fn err(&mut self, code: DiagnosticCode, msg: String) {
        self.diags.push(Diagnostic::error(code, msg));
    }

    fn define(&mut self, c: ColumnId) {
        if !self.defined_columns.insert(c) {
            self.err(DiagnosticCode::DuplicateColumn, format!("column c{} is defined more than once", c.0));
        }
    }

    fn plan(&mut self, p: &Plan) -> Scope {
        match p {
            Plan::Scan { binding, .. } => {
                if !self.scanned.insert(*binding) {
                    self.err(DiagnosticCode::DuplicateBinding, format!("binding b{} is scanned more than once", binding.0));
                }
                Scope { bindings: BTreeSet::from([*binding]), columns: BTreeSet::new() }
            }
            Plan::Filter { input, predicate } => {
                let s = self.plan(input);
                self.expr(predicate, &s);
                s
            }
            Plan::Join { left, right, .. } => {
                let mut l = self.plan(left);
                let r = self.plan(right);
                l.bindings.extend(r.bindings);
                l.columns.extend(r.columns);
                l
            }
            Plan::Aggregate { input, group_by, aggregates } => {
                let s = self.plan(input);
                let mut out = Scope::default();
                for g in group_by {
                    self.expr(&g.expr, &s);
                    self.define(g.column);
                    out.columns.insert(g.column);
                }
                for a in aggregates {
                    match &a.arg {
                        Some(e) => self.expr(e, &s),
                        None if a.func != AggregateFn::Count => self.err(
                            DiagnosticCode::MissingAggregateArgument,
                            format!("{} needs an argument", a.func.name()),
                        ),
                        None => {}
                    }
                    self.define(a.column);
                    out.columns.insert(a.column);
                }
                out
            }
            Plan::Project { input, columns } => {
                let s = self.plan(input);
                let mut out = Scope::default();
                for c in columns {
                    self.expr(&c.expr, &s);
                    self.define(c.column);
                    out.columns.insert(c.column);
                }
                out
            }
            Plan::Sort { input, keys } => {
                let s = self.plan(input);
                for k in keys {
                    self.expr(&k.expr, &s);
                }
                s
            }
            Plan::Limit { input, count, .. } => {
                let s = self.plan(input);
                if *count == 0 {
                    self.err(DiagnosticCode::ZeroLimit, "limit must be greater than zero".into());
                }
                s
            }
        }
    }

    fn expr(&mut self, e: &Expr, s: &Scope) {
        match e {
            Expr::Field(f) => {
                if !s.bindings.contains(&f.binding) {
                    self.err(DiagnosticCode::UnboundBinding, format!("binding b{} is not in scope here", f.binding.0));
                }
            }
            Expr::Column(c) => {
                if !s.columns.contains(c) {
                    self.err(DiagnosticCode::UnknownColumn, format!("column c{} is not in scope here", c.0));
                }
            }
            Expr::Literal(_) => {}
            Expr::Compare { left, right, .. } => {
                self.expr(left, s);
                self.expr(right, s);
            }
            Expr::And(es) | Expr::Or(es) => {
                if es.is_empty() {
                    self.err(DiagnosticCode::EmptyConnective, "and/or needs at least one operand".into());
                }
                for e in es {
                    self.expr(e, s);
                }
            }
            Expr::Not(e) | Expr::IsNull(e) => self.expr(e, s),
            Expr::TextMatch { input, .. } | Expr::InList { input, .. } | Expr::DateTrunc { input, .. } => self.expr(input, s),
        }
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::*;
    use nlqe_core::{AggregateFn, CompareOp, DiagnosticCode, Direction, EntityId, FieldId, RelationshipId};

    pub(crate) fn q3() -> QueryIr {
        let (b0, b1) = (BindingId(0), BindingId(1));
        QueryIr {
            root: Plan::Limit {
                count: 5,
                offset: 0,
                input: Box::new(Plan::Sort {
                    keys: vec![SortKey { expr: Expr::Column(ColumnId(1)), direction: Direction::Desc }],
                    input: Box::new(Plan::Aggregate {
                        group_by: vec![NamedExpr { column: ColumnId(0), name: "product".into(), expr: Expr::Field(FieldRef { binding: b1, field: FieldId(6) }) }],
                        aggregates: vec![AggregateExpr {
                            column: ColumnId(1),
                            name: "total sales".into(),
                            func: AggregateFn::Sum,
                            arg: Some(Expr::Field(FieldRef { binding: b0, field: FieldId(9) })),
                            distinct: false,
                        }],
                        input: Box::new(Plan::Join {
                            kind: JoinKind::Inner,
                            relationship: RelationshipId(0),
                            left: Box::new(Plan::Scan { entity: EntityId(1), binding: b0 }),
                            right: Box::new(Plan::Scan { entity: EntityId(2), binding: b1 }),
                        }),
                    }),
                }),
            },
            output: vec![
                OutputColumn { column: ColumnId(0), label: "product".into() },
                OutputColumn { column: ColumnId(1), label: "total sales".into() },
            ],
        }
    }

    fn scan() -> Plan {
        Plan::Scan { entity: EntityId(0), binding: BindingId(0) }
    }
    fn field(n: u32) -> Expr {
        Expr::Field(FieldRef { binding: BindingId(0), field: FieldId(n) })
    }
    fn codes(ir: &QueryIr) -> Vec<DiagnosticCode> {
        validate(ir).iter().map(|d| d.code).collect()
    }

    #[test]
    fn q3_is_valid() {
        assert!(validate(&q3()).is_empty());
    }

    #[test]
    fn aggregate_hides_bindings() {
        let mut ir = q3();
        if let Plan::Limit { input, .. } = &mut ir.root
            && let Plan::Sort { keys, .. } = input.as_mut()
        {
            keys[0].expr = Expr::Field(FieldRef { binding: BindingId(0), field: FieldId(9) });
        }
        assert_eq!(codes(&ir), [DiagnosticCode::UnboundBinding]);
    }

    #[test]
    fn unknown_output_column() {
        let ir = QueryIr { root: scan(), output: vec![OutputColumn { column: ColumnId(7), label: "x".into() }] };
        assert_eq!(codes(&ir), [DiagnosticCode::UnknownColumn]);
    }

    #[test]
    fn duplicate_column() {
        let col = |c| NamedExpr { column: ColumnId(c), name: "x".into(), expr: field(1) };
        let ir = QueryIr { root: Plan::Project { input: Box::new(scan()), columns: vec![col(0), col(0)] }, output: vec![] };
        assert_eq!(codes(&ir), [DiagnosticCode::DuplicateColumn]);
    }

    #[test]
    fn zero_limit() {
        let ir = QueryIr { root: Plan::Limit { input: Box::new(scan()), count: 0, offset: 0 }, output: vec![] };
        assert_eq!(codes(&ir), [DiagnosticCode::ZeroLimit]);
    }

    #[test]
    fn empty_connective() {
        let ir = QueryIr { root: Plan::Filter { input: Box::new(scan()), predicate: Expr::And(vec![]) }, output: vec![] };
        assert_eq!(codes(&ir), [DiagnosticCode::EmptyConnective]);
    }

    #[test]
    fn duplicate_binding() {
        let ir = QueryIr {
            root: Plan::Join { left: Box::new(scan()), right: Box::new(scan()), relationship: RelationshipId(0), kind: JoinKind::Inner },
            output: vec![],
        };
        assert_eq!(codes(&ir), [DiagnosticCode::DuplicateBinding]);
    }

    #[test]
    fn sum_needs_argument() {
        let agg = AggregateExpr { column: ColumnId(0), name: "s".into(), func: AggregateFn::Sum, arg: None, distinct: false };
        let ir = QueryIr { root: Plan::Aggregate { input: Box::new(scan()), group_by: vec![], aggregates: vec![agg] }, output: vec![] };
        assert_eq!(codes(&ir), [DiagnosticCode::MissingAggregateArgument]);
    }

    #[test]
    fn filter_after_aggregate_uses_columns() {
        let agg = AggregateExpr { column: ColumnId(0), name: "n".into(), func: AggregateFn::Count, arg: None, distinct: false };
        let having = Expr::Compare { op: CompareOp::Gt, left: Box::new(Expr::Column(ColumnId(0))), right: Box::new(Expr::Literal(Value::Int(3))) };
        let ir = QueryIr {
            root: Plan::Filter {
                input: Box::new(Plan::Aggregate { input: Box::new(scan()), group_by: vec![], aggregates: vec![agg] }),
                predicate: having,
            },
            output: vec![OutputColumn { column: ColumnId(0), label: "n".into() }],
        };
        assert!(validate(&ir).is_empty());
    }
}
