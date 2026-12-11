//! AST → Query IR.

use nlqe_core::{Alternative, DateTime, Diagnostic, DiagnosticCode, Direction, EntityId, FieldId, Outcome, Relation, Span};
use nlqe_ir::{
    AggregateExpr, BindingId, ColumnId, Expr, FieldRef, NamedExpr, OutputColumn, Plan, QueryIr, SortKey, Value,
};
use nlqe_parser::{AttributePhrase, Condition, Modifier, NounPhrase, Operand, QueryAst, Request, TermPhrase, ValueLit};
use nlqe_schema::{DataType, Schema, TermTarget};

use crate::suggest;

/// Everything analysis may depend on besides the AST and the schema.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AnalysisContext {
    pub now: DateTime,
    pub utc_offset_minutes: i32,
}

/// Child indices from the IR root (Join: 0 = left, 1 = right; unary: 0).
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct IrNodePath(pub Vec<u32>);

#[derive(Debug, Clone, PartialEq)]
pub struct Analysis {
    pub ir: QueryIr,
    /// Which source text each IR node came from.
    pub provenance: Vec<(IrNodePath, Span)>,
}

/// Resolves `ast` against `schema`. Every problem found is reported; the IR
/// is returned only when none is an error.
pub fn analyze(ast: &QueryAst, schema: &Schema, ctx: &AnalysisContext) -> Outcome<Analysis> {
    let mut a = Analyzer { schema, ctx, diags: Vec::new() };
    let result = a.query(ast);
    match result {
        Some(analysis) if !a.diags.iter().any(Diagnostic::is_error) => {
            // Defense in depth: invalid IR becomes a diagnostic, never a panic.
            let invalid = nlqe_ir::validate(&analysis.ir);
            if invalid.is_empty() {
                Outcome::ok_with(analysis, a.diags)
            } else {
                a.diags.extend(invalid.into_iter().map(|d| d.with_span(ast.span)));
                Outcome::fail(a.diags)
            }
        }
        _ => {
            if !a.diags.iter().any(Diagnostic::is_error) {
                a.diags.push(Diagnostic::error(DiagnosticCode::Unsupported, "this query is not supported yet").with_span(ast.span));
            }
            Outcome::fail(a.diags)
        }
    }
}

const B0: BindingId = BindingId(0);

struct Analyzer<'a> {
    schema: &'a Schema,
    ctx: &'a AnalysisContext,
    diags: Vec<Diagnostic>,
}

impl Analyzer<'_> {
    fn unsupported(&mut self, what: &str, span: Span) {
        self.diags.push(
            Diagnostic::error(DiagnosticCode::Unsupported, format!("{what} is not supported yet")).with_span(span),
        );
    }

    fn query(&mut self, ast: &QueryAst) -> Option<Analysis> {
        let (target, count) = match &ast.request {
            Request::List { target } => (target, false),
            Request::Count { target } => (target, true),
            Request::Measure { .. } => {
                self.unsupported("measuring values", ast.span);
                return None;
            }
        };
        let entity = self.entity(&target.head)?;
        let mut plan = Plan::Scan { entity, binding: B0 };
        let mut depth = 0u32;

        let mut wrap = |plan: Plan, f: &dyn Fn(Box<Plan>) -> Plan| {
            depth += 1;
            f(Box::new(plan))
        };
        let predicate = self.conditions(target, entity);
        if let Some(p) = predicate {
            plan = wrap(plan, &|input| Plan::Filter { input, predicate: p.clone() });
        }
        if !target.grouping.is_empty() {
            self.unsupported("grouping", target.span);
        }
        if count && (!target.ordering.is_empty() || target.limit.is_some()) {
            let span = target.ordering.first().map(|o| o.span).or(target.limit.as_ref().map(|l| l.span));
            self.unsupported("sorting or limiting a count", span.unwrap_or(target.span));
        }
        let mut keys = Vec::new();
        for o in &target.ordering {
            match &o.key {
                Operand::Attribute(attr) => {
                    if let Some(f) = self.field(entity, attr) {
                        keys.push(SortKey { expr: field(f), direction: o.direction.unwrap_or(Direction::Asc) });
                    }
                }
                _ => self.unsupported("sorting by a computed value", o.span),
            }
        }
        if !keys.is_empty() {
            plan = wrap(plan, &|input| Plan::Sort { input, keys: keys.clone() });
        }
        if let Some(l) = target.limit.as_ref().filter(|l| l.count == 0) {
            self.diags.push(
                Diagnostic::error(DiagnosticCode::ZeroLimit, "the limit must be at least 1").with_span(l.span),
            );
        }
        if let Some(l) = target.limit.as_ref().filter(|l| l.count > 0) {
            let count = l.count;
            plan = wrap(plan, &|input| Plan::Limit { input, count, offset: 0 });
        }

        let (root, output) = if count {
            let agg = AggregateExpr {
                column: ColumnId(0),
                name: "count".into(),
                func: nlqe_core::AggregateFn::Count,
                arg: None,
                distinct: false,
            };
            depth += 1;
            (
                Plan::Aggregate { input: Box::new(plan), group_by: vec![], aggregates: vec![agg] },
                vec![OutputColumn { column: ColumnId(0), label: "count".into() }],
            )
        } else {
            let e = self.schema.entity(entity);
            let shown: Vec<FieldId> =
                if e.default_display.is_empty() { e.fields.clone() } else { e.default_display.clone() };
            let columns: Vec<NamedExpr> = shown
                .iter()
                .enumerate()
                .map(|(i, &f)| NamedExpr { column: ColumnId(i as u32), name: self.schema.field(f).name.clone(), expr: field(f) })
                .collect();
            let output = columns.iter().map(|c| OutputColumn { column: c.column, label: c.name.clone() }).collect();
            depth += 1;
            (Plan::Project { input: Box::new(plan), columns }, output)
        };
        let provenance = vec![(IrNodePath(vec![0; depth as usize]), target.head.span)];
        Some(Analysis { ir: QueryIr { root, output }, provenance })
    }

    fn entity(&mut self, head: &TermPhrase) -> Option<EntityId> {
        let candidates: Vec<EntityId> = head
            .terms
            .iter()
            .filter_map(|t| match self.schema.term(*t) {
                Some(TermTarget::Entity(e)) => Some(*e),
                _ => None,
            })
            .collect();
        let words = head.words.join(" ");
        match candidates.as_slice() {
            [e] => Some(*e),
            [] if head.terms.is_empty() => {
                let names: Vec<&str> =
                    self.schema.entities().iter().flat_map(|e| [e.name.as_str(), e.plural.as_str()]).collect();
                let mut d = Diagnostic::error(DiagnosticCode::UnknownEntity, format!("unknown entity '{words}'"))
                    .with_span(head.span);
                for s in suggest(&words, &names) {
                    d = d.with_suggestion(s);
                }
                self.diags.push(d);
                None
            }
            [] => {
                self.diags.push(
                    Diagnostic::error(DiagnosticCode::NotAnEntity, format!("'{words}' is not something that can be listed"))
                        .with_span(head.span),
                );
                None
            }
            many => {
                let mut d = Diagnostic::error(DiagnosticCode::AmbiguousTerm, format!("'{words}' names several entities"))
                    .with_span(head.span);
                for e in many {
                    d = d.with_alternative(Alternative {
                        description: format!("entity '{}'", self.schema.entity(*e).name),
                        span: Some(head.span),
                    });
                }
                self.diags.push(d);
                None
            }
        }
    }

    fn field(&mut self, entity: EntityId, attr: &AttributePhrase) -> Option<FieldId> {
        let [term] = attr.path.as_slice() else {
            self.unsupported("attribute paths", attr.span);
            return None;
        };
        let candidates: Vec<FieldId> = term
            .terms
            .iter()
            .filter_map(|t| match self.schema.term(*t) {
                Some(TermTarget::Field(f)) if self.schema.field(*f).entity == entity => Some(*f),
                _ => None,
            })
            .collect();
        let words = term.words.join(" ");
        let ent = &self.schema.entity(entity).name;
        match candidates.as_slice() {
            [f] => Some(*f),
            [] => {
                let names: Vec<&str> =
                    self.schema.entity(entity).fields.iter().map(|&f| self.schema.field(f).name.as_str()).collect();
                let mut d = Diagnostic::error(DiagnosticCode::UnknownField, format!("'{words}' is not a field of {ent}"))
                    .with_span(attr.span);
                for s in suggest(&words, &names) {
                    d = d.with_suggestion(s);
                }
                self.diags.push(d);
                None
            }
            many => {
                let mut d = Diagnostic::error(DiagnosticCode::AmbiguousTerm, format!("'{words}' names several fields of {ent}"))
                    .with_span(attr.span);
                for f in many {
                    d = d.with_alternative(Alternative {
                        description: format!("field '{}' of {ent}", self.schema.field(*f).name),
                        span: Some(attr.span),
                    });
                }
                self.diags.push(d);
                None
            }
        }
    }

    fn conditions(&mut self, np: &NounPhrase, entity: EntityId) -> Option<Expr> {
        let mut preds = Vec::new();
        for m in &np.modifiers {
            match m {
                Modifier::Condition(c) => preds.extend(self.condition(c, entity)),
                Modifier::Prepositional { span, .. } | Modifier::Adjective { span, .. } => {
                    self.unsupported("this kind of modifier", *span)
                }
            }
        }
        match preds.len() {
            0 => None,
            1 => preds.pop(),
            _ => Some(Expr::And(preds)),
        }
    }

    fn condition(&mut self, c: &Condition, entity: EntityId) -> Option<Expr> {
        match c {
            Condition::And(cs) | Condition::Or(cs) => {
                let parts: Vec<Option<Expr>> = cs.iter().map(|c| self.condition(c, entity)).collect();
                let parts: Option<Vec<Expr>> = parts.into_iter().collect();
                let parts = parts?;
                Some(if matches!(c, Condition::And(_)) { Expr::And(parts) } else { Expr::Or(parts) })
            }
            Condition::Not(c) => Some(Expr::Not(Box::new(self.condition(c, entity)?))),
            Condition::Temporal { span, .. } => {
                self.unsupported("date conditions", *span);
                None
            }
            Condition::Compare { subject, relation, object, span } => {
                let (Operand::Attribute(attr), Operand::Value(v)) = (subject, object) else {
                    self.unsupported("this comparison", *span);
                    return None;
                };
                let f = self.field(entity, attr)?;
                let value = self.value(f, v)?;
                match relation {
                    Relation::Cmp(op) => Some(Expr::Compare { op: *op, left: Box::new(field(f)), right: Box::new(Expr::Literal(value)) }),
                    Relation::Text(op) => match value {
                        Value::String(pattern) => {
                            Some(Expr::TextMatch { op: *op, case_sensitive: false, input: Box::new(field(f)), pattern })
                        }
                        _ => {
                            self.mismatch(f, v);
                            None
                        }
                    },
                }
            }
        }
    }

    fn mismatch(&mut self, f: FieldId, v: &ValueLit) {
        let fd = self.schema.field(f);
        self.diags.push(
            Diagnostic::error(
                DiagnosticCode::TypeMismatch,
                format!("{} {} cannot be compared with {}", self.schema.entity(fd.entity).name, fd.name, describe(v)),
            )
            .with_span(value_span(v))
            .with_note(format!("'{}' holds {:?} values", fd.name, fd.data_type)),
        );
    }

    /// Warns when a field with declared known values is compared with something else.
    fn warn_unknown_value(&mut self, f: FieldId, text: &str, span: Span) {
        let fd = self.schema.field(f);
        if fd.known_values.is_empty() {
            return;
        }
        let names: Vec<&str> =
            fd.known_values.iter().flat_map(|k| std::iter::once(k.phrase.as_str()).chain(k.synonyms.iter().map(String::as_str))).collect();
        let mut d = Diagnostic::warning(
            DiagnosticCode::UnknownValue,
            format!("'{text}' is not a known {} (matching it literally)", fd.name),
        )
        .with_span(span)
        .with_note(format!("known values: {}", fd.known_values.iter().map(|k| k.phrase.as_str()).collect::<Vec<_>>().join(", ")));
        for s in suggest(text, &names) {
            d = d.with_suggestion(s);
        }
        self.diags.push(d);
    }

    fn value(&mut self, f: FieldId, v: &ValueLit) -> Option<Value> {
        let fd = self.schema.field(f);
        let known = |phrase: &str| {
            fd.known_values
                .iter()
                .find(|k| k.phrase.eq_ignore_ascii_case(phrase) || k.synonyms.iter().any(|s| s.eq_ignore_ascii_case(phrase)))
                .map(|k| k.stored.clone())
        };
        let out = match (&fd.data_type, v) {
            (DataType::Integer, ValueLit::Number { text, .. }) => text.parse::<i64>().ok().map(Value::Int),
            (DataType::Float, ValueLit::Number { text, .. }) => text.parse::<f64>().ok().map(Value::Float),
            (DataType::Decimal, ValueLit::Number { text, .. }) => Some(Value::Decimal(text.clone())),
            (DataType::String | DataType::Identifier, ValueLit::Number { text, .. }) => Some(Value::String(text.clone())),
            (DataType::String | DataType::Identifier, ValueLit::Text { text, .. }) => Some(Value::String(match known(text) {
                Some(stored) => stored,
                None => {
                    self.warn_unknown_value(f, text, value_span(v));
                    text.clone()
                }
            })),
            (DataType::String | DataType::Identifier, ValueLit::Term(t)) => {
                let stored = t.terms.iter().find_map(|r| match self.schema.term(*r) {
                    Some(TermTarget::Value { field, index }) if *field == f => {
                        Some(fd.known_values[*index].stored.clone())
                    }
                    _ => None,
                });
                Some(Value::String(match stored {
                    Some(stored) => stored,
                    None => {
                        let words = t.words.join(" ");
                        self.warn_unknown_value(f, &words, t.span);
                        words
                    }
                }))
            }
            (DataType::Date, ValueLit::Date { date, .. }) => Some(Value::Date(*date)),
            (DataType::DateTime, ValueLit::Date { date, .. }) => {
                Some(Value::DateTime(DateTime::start_of_day(*date, self.ctx.utc_offset_minutes)))
            }
            _ => None,
        };
        if out.is_none() {
            self.mismatch(f, v);
        }
        out
    }
}

fn field(f: FieldId) -> Expr {
    Expr::Field(FieldRef { binding: B0, field: f })
}

fn describe(v: &ValueLit) -> String {
    match v {
        ValueLit::Number { text, .. } => format!("the number {text}"),
        ValueLit::Text { text, .. } => format!("the text \"{text}\""),
        ValueLit::Date { date, .. } => format!("the date {date}"),
        ValueLit::Term(t) => format!("'{}'", t.words.join(" ")),
    }
}

fn value_span(v: &ValueLit) -> Span {
    match v {
        ValueLit::Number { span, .. } | ValueLit::Text { span, .. } | ValueLit::Date { span, .. } => *span,
        ValueLit::Term(t) => t.span,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::SchemaNames;
    use nlqe_core::{DateTime, DiagnosticCode, Outcome};
    use nlqe_ir::print_ir;
    use nlqe_lexer::{Lexicon, classify, tokenize};
    use nlqe_parser::{mvp_grammar, parse};
    use nlqe_schema::{DataType, Schema, SchemaBuilder, sample_schema};

    fn run_with(src: &str, schema: &Schema) -> Outcome<Analysis> {
        let mut lx = Lexicon::english();
        lx.add_domain_terms(schema.vocabulary());
        let lattice = classify(tokenize(src).value.unwrap(), &lx);
        let ast = parse(&lattice, &mvp_grammar(), src);
        let ast = ast.value.unwrap_or_else(|| panic!("parse failed: {:?}", ast.diagnostics));
        let ctx = AnalysisContext { now: DateTime::from_unix_seconds(1_765_411_200), utc_offset_minutes: 0 };
        analyze(&ast, schema, &ctx)
    }
    fn run(src: &str) -> Outcome<Analysis> {
        run_with(src, &sample_schema())
    }

    #[test]
    fn list_query_to_ir() {
        let s = sample_schema();
        let a = run("show all orders with amount over 100 and status \"cancelled\" sorted by amount desc limit 5").value.unwrap();
        assert_eq!(
            print_ir(&a.ir, &SchemaNames(&s)),
            "Project [c0: b0.number, c1: b0.customer name, c2: b0.amount, c3: b0.status]
  Limit 5
    Sort [b0.amount desc]
      Filter ((b0.amount > 100) and (b0.status = \"cancelled\"))
        Scan order as b0
Output c0 as \"number\", c1 as \"customer name\", c2 as \"amount\", c3 as \"status\"
"
        );
        assert_eq!(a.provenance[0].0, IrNodePath(vec![0, 0, 0, 0]));
    }

    #[test]
    fn count_with_known_value() {
        let s = sample_schema();
        let a = run("how many orders where status is canceled").value.unwrap();
        assert_eq!(
            print_ir(&a.ir, &SchemaNames(&s)),
            "Aggregate group=[] aggs=[c0: count(*)]
  Filter (b0.status = \"cancelled\")
    Scan order as b0
Output c0 as \"count\"
"
        );
    }

    #[test]
    fn city_resolved_by_target_entity() {
        let s = sample_schema();
        let a = run("show customers with city \"São Paulo\"").value.unwrap();
        assert!(print_ir(&a.ir, &SchemaNames(&s)).contains("Filter (b0.city = \"São Paulo\")"));
    }

    #[test]
    fn value_coercion_by_field_type() {
        let s = sample_schema();
        let p = print_ir(&run("show orders with quantity at least 3 or customer name contains \"ana\"").value.unwrap().ir, &SchemaNames(&s));
        assert!(p.contains("Filter ((b0.quantity >= 3) or contains(b0.customer name, \"ana\")/i)"), "{p}");
        assert_eq!(run("show orders with quantity over 2.5").diagnostics[0].code, DiagnosticCode::TypeMismatch);
    }

    #[test]
    fn diagnostics_not_guesses() {
        let d = &run("show oders").diagnostics[0];
        assert_eq!((d.code, d.suggestions.clone()), (DiagnosticCode::UnknownEntity, vec!["orders".to_string(), "order".to_string()]));
        assert_eq!(run("show orders with age over 3").diagnostics[0].code, DiagnosticCode::UnknownField);
        assert_eq!(run("show orders with amount over \"cheap\"").diagnostics[0].code, DiagnosticCode::TypeMismatch);
        assert_eq!(run("how many orders sorted by amount").diagnostics[0].code, DiagnosticCode::Unsupported);
        assert_eq!(run("show amount").diagnostics[0].code, DiagnosticCode::NotAnEntity);
        let d = &run("show orders with amout over 3").diagnostics[0];
        assert_eq!((d.code, d.suggestions.clone()), (DiagnosticCode::UnknownField, vec!["amount".to_string()]));
    }

    #[test]
    fn zero_limit_is_an_error_not_a_panic() {
        let d = &run("show orders sorted by amount limit 0").diagnostics[0];
        assert_eq!(d.code, DiagnosticCode::ZeroLimit);
        assert!(d.span.is_some());
    }

    #[test]
    fn unknown_value_of_enumerated_field_warns() {
        let out = run("show orders with status shipd");
        assert!(out.value.is_some());
        let d = &out.diagnostics[0];
        assert_eq!((d.code, d.severity), (DiagnosticCode::UnknownValue, nlqe_core::Severity::Warning));
        assert_eq!(d.suggestions, ["shipped"]);
        assert!(run("show orders with status shipped").diagnostics.is_empty());
        assert!(run("show customers with city Lisbon").diagnostics.is_empty());
    }

    #[test]
    fn ambiguous_synonym_reported() {
        let mut b = SchemaBuilder::new();
        let item = b.entity("item", "items", "items");
        let id = b.field(item, "id", &["_id"], DataType::Identifier);
        b.identity(item, id);
        let price = b.field(item, "price", &["price"], DataType::Decimal);
        let weight = b.field(item, "weight", &["weight"], DataType::Decimal);
        b.field_synonym(price, "value");
        b.field_synonym(weight, "value");
        let schema = b.build().value.unwrap();
        let d = &run_with("show items with value over 3", &schema).diagnostics[0];
        assert_eq!(d.code, DiagnosticCode::AmbiguousTerm);
        assert_eq!(d.alternatives.len(), 2);
    }
}
