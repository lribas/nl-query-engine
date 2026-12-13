//! Parse tree → AST, driven by each production's [`AstAction`].

use nlqe_core::{Date, Diagnostic, DiagnosticCode, Relation, CompareOp, TermRef, Span};
use nlqe_lexer::LexCategory;

use crate::ast::*;
use crate::{AstAction, Grammar, ParseTree};

/// Builds the AST for one parse tree. Fails only on values the grammar
/// accepts but the AST cannot hold (e.g. `limit 2.5`).
pub fn build_ast(tree: &ParseTree, grammar: &Grammar, _source: &str) -> Result<QueryAst, Diagnostic> {
    match (Builder { grammar }).build(tree)? {
        Built::Query(q) => Ok(q),
        other => unreachable!("start symbol built {other:?}"),
    }
}

#[derive(Debug)]
struct Leaf {
    category: LexCategory,
    words: Vec<String>,
    text: String,
    terms: Vec<TermRef>,
    span: Span,
}

#[derive(Debug)]
enum Built {
    Nothing,
    Leaf(Leaf),
    Query(QueryAst),
    Np(NounPhrase),
    Term(TermPhrase),
    Attr(AttributePhrase),
    Value(ValueLit),
    Cond(Condition),
    CondModifier(Condition),
    Order(OrderPhrase),
    Limit(LimitPhrase),
}

struct Builder<'g> {
    grammar: &'g Grammar,
}

fn term_phrase(l: Leaf) -> TermPhrase {
    TermPhrase { words: l.words, terms: l.terms, span: l.span }
}

impl Builder<'_> {
    fn build(&self, tree: &ParseTree) -> Result<Built, Diagnostic> {
        let (production, children, span) = match tree {
            ParseTree::Leaf { category, words, text, terms, span } => {
                return Ok(Built::Leaf(Leaf {
                    category: *category,
                    words: words.clone(),
                    text: text.clone(),
                    terms: terms.clone(),
                    span: *span,
                }));
            }
            ParseTree::Node { production, children, span } => (*production, children, *span),
        };
        let mut kids: Vec<Built> = Vec::new();
        for c in children {
            match self.build(c)? {
                Built::Nothing => {}
                b => kids.push(b),
            }
        }
        let action = self.grammar.production(production).action;
        let mut it = kids.into_iter();
        Ok(match action {
            AstAction::PassThrough => it.next().unwrap_or(Built::Nothing),
            AstAction::ListRequest | AstAction::CountRequest => {
                let (_, Some(Built::Np(target))) = (it.next(), it.next()) else { unreachable!() };
                let (form, request) = if action == AstAction::ListRequest {
                    (Form::Command, Request::List { target })
                } else {
                    (Form::Question, Request::Count { target })
                };
                Built::Query(QueryAst { form, request, span })
            }
            AstAction::NounPhrase => {
                let mut np = NounPhrase {
                    quantifier: None,
                    head: TermPhrase { words: vec![], terms: vec![], span },
                    modifiers: vec![],
                    grouping: vec![],
                    ordering: vec![],
                    limit: None,
                    span,
                };
                for k in it {
                    match k {
                        Built::Leaf(Leaf { category: LexCategory::Quantifier(q), .. }) => np.quantifier = Some(q),
                        Built::Leaf(_) => {}
                        Built::Term(t) => np.head = t,
                        Built::CondModifier(c) => np.modifiers.push(Modifier::Condition(c)),
                        Built::Order(o) => np.ordering.push(o),
                        Built::Limit(l) => np.limit = Some(l),
                        other => unreachable!("noun phrase child {other:?}"),
                    }
                }
                Built::Np(np)
            }
            AstAction::TermPhrase => {
                let Some(Built::Leaf(l)) = it.next() else { unreachable!() };
                Built::Term(term_phrase(l))
            }
            AstAction::AttributePhrase => {
                let Some(Built::Leaf(l)) = it.next() else { unreachable!() };
                Built::Attr(AttributePhrase { path: vec![term_phrase(l)], span })
            }
            AstAction::ValueLiteral => {
                let Some(Built::Leaf(l)) = it.next() else { unreachable!() };
                let s = l.span;
                Built::Value(match l.category {
                    LexCategory::Number => ValueLit::Number { text: l.words.concat(), span: s },
                    LexCategory::Literal => {
                        let inner = l.text.strip_prefix('"').unwrap_or(&l.text);
                        ValueLit::Text { text: inner.strip_suffix('"').unwrap_or(inner).to_string(), span: s }
                    }
                    LexCategory::Date => match Date::parse_iso(&l.text) {
                        Some(date) => ValueLit::Date { date, span: s },
                        None => ValueLit::Text { text: l.text, span: s },
                    },
                    LexCategory::Term(_) => ValueLit::Term(term_phrase(l)),
                    _ => ValueLit::Text { text: l.text, span: s },
                })
            }
            AstAction::ConditionModifier => {
                let (_, Some(Built::Cond(c))) = (it.next(), it.next()) else { unreachable!() };
                Built::CondModifier(c)
            }
            AstAction::And | AstAction::Or => {
                let (Some(Built::Cond(l)), _, Some(Built::Cond(r))) = (it.next(), it.next(), it.next()) else {
                    unreachable!()
                };
                Built::Cond(match (action, l) {
                    (AstAction::And, Condition::And(mut v)) => {
                        v.push(r);
                        Condition::And(v)
                    }
                    (AstAction::Or, Condition::Or(mut v)) => {
                        v.push(r);
                        Condition::Or(v)
                    }
                    (AstAction::And, l) => Condition::And(vec![l, r]),
                    (_, l) => Condition::Or(vec![l, r]),
                })
            }
            AstAction::Not => {
                let (_, Some(Built::Cond(c))) = (it.next(), it.next()) else { unreachable!() };
                Built::Cond(Condition::Not(Box::new(c)))
            }
            AstAction::Compare => {
                let rest: Vec<Built> = it.collect();
                let (attr, relation, value) = match <[Built; 3]>::try_from(rest) {
                    Ok([Built::Attr(a), Built::Leaf(Leaf { category: LexCategory::Comparison(r), .. }), Built::Value(v)]) => {
                        (a, r, v)
                    }
                    Ok(_) => unreachable!(),
                    Err(rest) => match <[Built; 2]>::try_from(rest) {
                        Ok([Built::Attr(a), Built::Value(v)]) => (a, Relation::Cmp(CompareOp::Eq), v),
                        _ => unreachable!(),
                    },
                };
                Built::Cond(Condition::Compare {
                    subject: Operand::Attribute(attr),
                    relation,
                    object: Operand::Value(value),
                    span,
                })
            }
            AstAction::Ordering => {
                let (_, Some(Built::Attr(a))) = (it.next(), it.next()) else { unreachable!() };
                let direction = match it.next() {
                    Some(Built::Leaf(Leaf { category: LexCategory::Direction(d), .. })) => Some(d),
                    _ => None,
                };
                Built::Order(OrderPhrase { key: Operand::Attribute(a), direction, span })
            }
            AstAction::Limit => {
                let (_, Some(Built::Leaf(n))) = (it.next(), it.next()) else { unreachable!() };
                let text = n.words.concat();
                let count = text.parse::<u64>().map_err(|_| {
                    Diagnostic::error(DiagnosticCode::InvalidNumber, format!("limit must be a whole number, not {text}"))
                        .with_span(n.span)
                })?;
                Built::Limit(LimitPhrase { count, span })
            }
            other => unreachable!("action {other:?} is not used by this builder yet"),
        })
    }
}
