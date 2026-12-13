//! Stable, human-readable AST printer.

use crate::ast::*;

/// Prints the AST as an indented tree (two spaces per level, no spans).
pub fn print_ast(ast: &QueryAst) -> String {
    let mut p = Printer { out: String::new() };
    p.line(0, &format!("Query {:?}", ast.form));
    match &ast.request {
        Request::List { target } => {
            p.line(1, "List");
            p.noun_phrase(2, target);
        }
        Request::Count { target } => {
            p.line(1, "Count");
            p.noun_phrase(2, target);
        }
        Request::Measure { measures, target } => {
            p.line(1, "Measure");
            for m in measures {
                p.measure(2, m);
            }
            if let Some(t) = target {
                p.noun_phrase(2, t);
            }
        }
    }
    p.out
}

fn words(t: &TermPhrase) -> String {
    format!("\"{}\"", t.words.join(" "))
}

struct Printer {
    out: String,
}

impl Printer {
    fn line(&mut self, depth: usize, text: &str) {
        self.out.push_str(&"  ".repeat(depth));
        self.out.push_str(text);
        self.out.push('\n');
    }

    fn noun_phrase(&mut self, d: usize, np: &NounPhrase) {
        let quant = np.quantifier.map(|q| format!(" quantifier={q:?}")).unwrap_or_default();
        self.line(d, &format!("NounPhrase {}{quant}", words(&np.head)));
        for m in &np.modifiers {
            match m {
                Modifier::Prepositional { prep, object, .. } => {
                    self.line(d + 1, &format!("Prepositional {prep:?}"));
                    self.noun_phrase(d + 2, object);
                }
                Modifier::Condition(c) => self.condition(d + 1, c),
                Modifier::Adjective { word, .. } => self.line(d + 1, &format!("Adjective {}", words(word))),
            }
        }
        if !np.grouping.is_empty() {
            self.line(d + 1, "GroupBy");
            for a in &np.grouping {
                self.attribute(d + 2, a);
            }
        }
        for o in &np.ordering {
            let dir = o.direction.map_or("default".to_string(), |x| format!("{x:?}"));
            self.line(d + 1, &format!("OrderBy {dir}"));
            self.operand(d + 2, &o.key);
        }
        if let Some(l) = &np.limit {
            self.line(d + 1, &format!("Limit {}", l.count));
        }
    }

    fn condition(&mut self, d: usize, c: &Condition) {
        match c {
            Condition::And(cs) | Condition::Or(cs) => {
                self.line(d, if matches!(c, Condition::And(_)) { "And" } else { "Or" });
                for c in cs {
                    self.condition(d + 1, c);
                }
            }
            Condition::Not(c) => {
                self.line(d, "Not");
                self.condition(d + 1, c);
            }
            Condition::Compare { subject, relation, object, .. } => {
                self.line(d, &format!("Compare {relation:?}"));
                self.operand(d + 1, subject);
                self.operand(d + 1, object);
            }
            Condition::Temporal { subject, expr, .. } => {
                self.line(d, "Temporal");
                if let Some(a) = subject {
                    self.attribute(d + 1, a);
                }
                self.line(d + 1, &format!("{expr:?}"));
            }
        }
    }

    fn operand(&mut self, d: usize, o: &Operand) {
        match o {
            Operand::Attribute(a) => self.attribute(d, a),
            Operand::Measure(m) => self.measure(d, m),
            Operand::Value(v) => {
                let text = match v {
                    ValueLit::Number { text, .. } => text.clone(),
                    ValueLit::Text { text, .. } => format!("\"{text}\""),
                    ValueLit::Date { date, .. } => date.to_string(),
                    ValueLit::Term(t) => format!("term {}", words(t)),
                };
                self.line(d, &format!("Value {text}"));
            }
        }
    }

    fn attribute(&mut self, d: usize, a: &AttributePhrase) {
        let path: Vec<String> = a.path.iter().map(words).collect();
        self.line(d, &format!("Attribute {}", path.join(" . ")));
    }

    fn measure(&mut self, d: usize, m: &MeasurePhrase) {
        self.line(d, &format!("Measure {:?}", m.func));
        if let Some(a) = &m.of {
            self.attribute(d + 1, a);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use nlqe_core::{CompareOp, Direction, Relation, Span};
    use nlqe_lexer::{Prep, Quantifier};

    const S: Span = Span { start: 0, end: 0 };

    fn tp(w: &str) -> TermPhrase {
        TermPhrase { words: vec![w.into()], terms: vec![], span: S }
    }
    fn np(head: &str) -> NounPhrase {
        NounPhrase { quantifier: None, head: tp(head), modifiers: vec![], grouping: vec![], ordering: vec![], limit: None, span: S }
    }
    fn attr(w: &str) -> AttributePhrase {
        AttributePhrase { path: vec![tp(w)], span: S }
    }

    #[test]
    fn prints_list_with_prepositional_modifier() {
        let mut customers = np("customers");
        customers.quantifier = Some(Quantifier::All);
        customers.modifiers.push(Modifier::Prepositional { prep: Prep::In, object: np("lisbon"), span: S });
        let ast = QueryAst { form: Form::Command, request: Request::List { target: customers }, span: S };
        assert_eq!(
            print_ast(&ast),
            "Query Command\n  List\n    NounPhrase \"customers\" quantifier=All\n      Prepositional In\n        NounPhrase \"lisbon\"\n"
        );
    }

    #[test]
    fn prints_conditions_ordering_and_limit() {
        let mut orders = np("orders");
        orders.modifiers.push(Modifier::Condition(Condition::And(vec![
            Condition::Compare {
                subject: Operand::Attribute(attr("amount")),
                relation: Relation::Cmp(CompareOp::Gt),
                object: Operand::Value(ValueLit::Number { text: "100".into(), span: S }),
                span: S,
            },
            Condition::Not(Box::new(Condition::Compare {
                subject: Operand::Attribute(AttributePhrase { path: vec![tp("customer"), tp("city")], span: S }),
                relation: Relation::Cmp(CompareOp::Eq),
                object: Operand::Value(ValueLit::Term(tp("lisbon"))),
                span: S,
            })),
        ])));
        orders.ordering.push(OrderPhrase { key: Operand::Attribute(attr("amount")), direction: Some(Direction::Desc), span: S });
        orders.limit = Some(LimitPhrase { count: 5, span: S });
        let ast = QueryAst { form: Form::Question, request: Request::Count { target: orders }, span: S };
        assert_eq!(
            print_ast(&ast),
            "Query Question
  Count
    NounPhrase \"orders\"
      And
        Compare Cmp(Gt)
          Attribute \"amount\"
          Value 100
        Not
          Compare Cmp(Eq)
            Attribute \"customer\" . \"city\"
            Value term \"lisbon\"
      OrderBy Desc
        Attribute \"amount\"
      Limit 5
"
        );
    }
}
