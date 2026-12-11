//! The grammar for the MVP language subset: single-entity selection and
//! counting with AND/OR/NOT conditions, ordering and limits.

use nlqe_core::LogicalOp;
use nlqe_lexer::{CategoryKind as K, LexCategory, Prep, QuestionWord};

use crate::{AstAction as A, CategoryPattern, Grammar, GrammarBuilder, Symbol};

/// Builds the MVP grammar. Panics if it is invalid (a programming error).
pub fn mvp_grammar() -> Grammar {
    let mut g = GrammarBuilder::new();
    let kind = |k| Symbol::Terminal(CategoryPattern::Kind(k));
    let exact = |c| Symbol::Terminal(CategoryPattern::Exact(c));

    let query = g.nonterminal("Query");
    let np = g.nonterminal("NP");
    let quant = g.nonterminal("QuantOpt");
    let head = g.nonterminal("Head");
    let cond = g.nonterminal("CondOpt");
    let disj = g.nonterminal("Disj");
    let conj = g.nonterminal("Conj");
    let unary = g.nonterminal("Unary");
    let atom = g.nonterminal("Atom");
    let attr = g.nonterminal("Attr");
    let value = g.nonterminal("Value");
    let order = g.nonterminal("OrderOpt");
    let dir = g.nonterminal("DirOpt");
    let limit = g.nonterminal("LimitOpt");
    let nt = Symbol::NonTerminal;

    g.production(query, vec![kind(K::Command), nt(np)], A::ListRequest);
    g.production(query, vec![exact(LexCategory::QuestionWord(QuestionWord::HowMany)), nt(np)], A::CountRequest);
    g.production(np, vec![nt(quant), nt(head), nt(cond), nt(order), nt(limit)], A::NounPhrase);
    g.production(quant, vec![], A::PassThrough);
    g.production(quant, vec![kind(K::Quantifier)], A::PassThrough);
    g.production(quant, vec![kind(K::Determiner)], A::PassThrough);
    g.production(head, vec![kind(K::Term)], A::TermPhrase);
    g.production(head, vec![kind(K::Content)], A::TermPhrase);
    g.production(cond, vec![], A::PassThrough);
    g.production(cond, vec![exact(LexCategory::Preposition(Prep::With)), nt(disj)], A::ConditionModifier);
    g.production(cond, vec![kind(K::Relative), nt(disj)], A::ConditionModifier);
    g.production(disj, vec![nt(disj), exact(LexCategory::Logical(LogicalOp::Or)), nt(conj)], A::Or);
    g.production(disj, vec![nt(conj)], A::PassThrough);
    g.production(conj, vec![nt(conj), exact(LexCategory::Logical(LogicalOp::And)), nt(unary)], A::And);
    g.production(conj, vec![nt(unary)], A::PassThrough);
    g.production(unary, vec![exact(LexCategory::Logical(LogicalOp::Not)), nt(unary)], A::Not);
    g.production(unary, vec![nt(atom)], A::PassThrough);
    g.production(atom, vec![nt(attr), kind(K::Comparison), nt(value)], A::Compare);
    g.production(atom, vec![nt(attr), nt(value)], A::Compare);
    g.production(attr, vec![kind(K::Term)], A::AttributePhrase);
    g.production(attr, vec![kind(K::Content)], A::AttributePhrase);
    for k in [K::Number, K::Literal, K::Date, K::Term, K::Content] {
        g.production(value, vec![kind(k)], A::ValueLiteral);
    }
    g.production(order, vec![], A::PassThrough);
    g.production(order, vec![kind(K::OrderMarker), nt(attr), nt(dir)], A::Ordering);
    g.production(dir, vec![], A::PassThrough);
    g.production(dir, vec![kind(K::Direction)], A::PassThrough);
    g.production(limit, vec![], A::PassThrough);
    g.production(limit, vec![kind(K::LimitMarker), kind(K::Number)], A::Limit);

    let out = g.build(query);
    match out.value {
        Some(grammar) => grammar,
        None => panic!("MVP grammar is invalid: {:?}", out.diagnostics),
    }
}
