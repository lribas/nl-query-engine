//! Earley chart parser over the lexical lattice.
//!
//! Terminals are lattice readings, so one terminal may span several tokens.
//! ε-productions use the Aycock–Horspool nullable rule. Every complete parse
//! is enumerated (up to a cap), which makes ambiguity detection exact.

use std::collections::{BTreeMap, BTreeSet};

use nlqe_core::{Diagnostic, DiagnosticCode, Outcome, Span, TermRef};
use nlqe_lexer::{LexCategory, LexLattice};

use crate::ast::QueryAst;
use crate::{Grammar, NonTerminalId, ProductionId, Symbol, build_ast, print_ast};

/// A derivation tree.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ParseTree {
    Node { production: ProductionId, children: Vec<ParseTree>, span: Span },
    Leaf { category: LexCategory, words: Vec<String>, text: String, terms: Vec<TermRef>, span: Span },
}

impl ParseTree {
    pub fn span(&self) -> Span {
        match self {
            ParseTree::Node { span, .. } | ParseTree::Leaf { span, .. } => *span,
        }
    }
}

/// A terminal candidate: one reading, with `Term` readings of the same extent merged.
#[derive(Debug, Clone)]
struct Terminal {
    category: LexCategory,
    len: usize,
    terms: Vec<TermRef>,
    span: Span,
}

fn terminals(lattice: &LexLattice) -> Vec<Vec<Terminal>> {
    lattice
        .readings
        .iter()
        .map(|rs| {
            let mut out: Vec<Terminal> = Vec::new();
            for r in rs {
                if let LexCategory::Term(t) = r.category
                    && let Some(prev) =
                        out.iter_mut().find(|p| matches!(p.category, LexCategory::Term(_)) && p.len == r.len)
                {
                    prev.terms.push(t);
                    prev.terms.sort();
                    continue;
                }
                let terms = if let LexCategory::Term(t) = r.category { vec![t] } else { vec![] };
                out.push(Terminal { category: r.category, len: r.len, terms, span: r.span });
            }
            out
        })
        .collect()
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
struct Item {
    production: ProductionId,
    dot: usize,
    origin: usize,
}

struct Chart<'g> {
    grammar: &'g Grammar,
    sets: Vec<Vec<Item>>,
    seen: Vec<BTreeSet<Item>>,
    nullable: BTreeSet<NonTerminalId>,
}

fn nullable_set(g: &Grammar) -> BTreeSet<NonTerminalId> {
    let mut n = BTreeSet::new();
    loop {
        let before = n.len();
        for p in &g.productions {
            if p.rhs.iter().all(|s| matches!(s, Symbol::NonTerminal(x) if n.contains(x))) {
                n.insert(p.lhs);
            }
        }
        if n.len() == before {
            return n;
        }
    }
}

impl Chart<'_> {
    fn add(&mut self, at: usize, item: Item) {
        if self.seen[at].insert(item) {
            self.sets[at].push(item);
        }
    }

    fn next_symbol(&self, item: &Item) -> Option<Symbol> {
        self.grammar.production(item.production).rhs.get(item.dot).copied()
    }

    fn run(&mut self, terms: &[Vec<Terminal>]) {
        let n = terms.len();
        for p in self.grammar.productions_for(self.grammar.start) {
            let item = Item { production: p.id, dot: 0, origin: 0 };
            self.add(0, item);
        }
        for i in 0..=n {
            let mut k = 0;
            while k < self.sets[i].len() {
                let item = self.sets[i][k];
                k += 1;
                match self.next_symbol(&item) {
                    Some(Symbol::NonTerminal(b)) => {
                        let ids: Vec<ProductionId> = self.grammar.productions_for(b).map(|p| p.id).collect();
                        for id in ids {
                            self.add(i, Item { production: id, dot: 0, origin: i });
                        }
                        if self.nullable.contains(&b) {
                            self.add(i, Item { dot: item.dot + 1, ..item });
                        }
                    }
                    Some(Symbol::Terminal(pat)) => {
                        if i < n {
                            for t in &terms[i] {
                                if pat.matches(&t.category) && i + t.len <= n {
                                    self.add(i + t.len, Item { dot: item.dot + 1, ..item });
                                }
                            }
                        }
                    }
                    None => {
                        let lhs = self.grammar.production(item.production).lhs;
                        let waiting: Vec<Item> = self.sets[item.origin]
                            .iter()
                            .filter(|w| self.next_symbol(w) == Some(Symbol::NonTerminal(lhs)))
                            .copied()
                            .collect();
                        for w in waiting {
                            self.add(i, Item { dot: w.dot + 1, ..w });
                        }
                    }
                }
            }
        }
    }
}

struct Forest<'a> {
    grammar: &'a Grammar,
    terms: &'a [Vec<Terminal>],
    lattice: &'a LexLattice,
    /// (nonterminal, origin) pairs completed at each position.
    completed: Vec<BTreeSet<(NonTerminalId, usize)>>,
    max: usize,
    memo: BTreeMap<(NonTerminalId, usize, usize), Vec<ParseTree>>,
    active: BTreeSet<(NonTerminalId, usize, usize)>,
}

impl Forest<'_> {
    fn offset(&self, pos: usize) -> usize {
        match self.lattice.tokens.get(pos) {
            Some(t) => t.span.start,
            None => self.lattice.tokens.last().map_or(0, |t| t.span.end),
        }
    }

    fn trees(&mut self, nt: NonTerminalId, s: usize, e: usize) -> Vec<ParseTree> {
        if !self.completed[e].contains(&(nt, s)) {
            return vec![];
        }
        if let Some(t) = self.memo.get(&(nt, s, e)) {
            return t.clone();
        }
        if !self.active.insert((nt, s, e)) {
            return vec![];
        }
        let mut out = Vec::new();
        let prods: Vec<ProductionId> = self.grammar.productions_for(nt).map(|p| p.id).collect();
        for id in prods {
            let rhs = self.grammar.production(id).rhs.clone();
            for children in self.sequences(&rhs, s, e) {
                let span = if s < e {
                    Span::new(self.offset(s), self.lattice.tokens[e - 1].span.end)
                } else {
                    Span::new(self.offset(s), self.offset(s))
                };
                out.push(ParseTree::Node { production: id, children, span });
                if out.len() >= self.max {
                    break;
                }
            }
            if out.len() >= self.max {
                break;
            }
        }
        self.active.remove(&(nt, s, e));
        self.memo.insert((nt, s, e), out.clone());
        out
    }

    /// All ways `rhs` derives exactly tokens `[s, e)`.
    fn sequences(&mut self, rhs: &[Symbol], s: usize, e: usize) -> Vec<Vec<ParseTree>> {
        let Some((first, rest)) = rhs.split_first() else {
            return if s == e { vec![vec![]] } else { vec![] };
        };
        let mut out = Vec::new();
        let mut heads: Vec<(ParseTree, usize)> = Vec::new();
        match first {
            Symbol::Terminal(pat) => {
                if s < e {
                    for t in &self.terms[s] {
                        if pat.matches(&t.category) && s + t.len <= e {
                            let toks = &self.lattice.tokens[s..s + t.len];
                            heads.push((
                                ParseTree::Leaf {
                                    category: t.category,
                                    words: toks.iter().map(|t| t.norm.clone()).collect(),
                                    text: toks.iter().map(|t| t.text.as_str()).collect::<Vec<_>>().join(" "),
                                    terms: t.terms.clone(),
                                    span: t.span,
                                },
                                s + t.len,
                            ));
                        }
                    }
                }
            }
            Symbol::NonTerminal(b) => {
                for m in s..=e {
                    for t in self.trees(*b, s, m) {
                        heads.push((t, m));
                    }
                }
            }
        }
        for (head, m) in heads {
            for mut tail in self.sequences(rest, m, e) {
                tail.insert(0, head.clone());
                out.push(tail);
                if out.len() >= self.max {
                    return out;
                }
            }
        }
        out
    }
}

/// All complete parses (at most `max_trees`), in deterministic order.
pub fn parse_trees(lattice: &LexLattice, grammar: &Grammar, max_trees: usize) -> Result<Vec<ParseTree>, Diagnostic> {
    let n = lattice.tokens.len();
    if n == 0 {
        return Err(Diagnostic::error(DiagnosticCode::EmptyQuery, "the query is empty")
            .with_suggestion("try: show all orders with amount over 100"));
    }
    let terms = terminals(lattice);
    let mut chart =
        Chart { grammar, sets: vec![Vec::new(); n + 1], seen: vec![BTreeSet::new(); n + 1], nullable: nullable_set(grammar) };
    chart.run(&terms);

    let completed: Vec<BTreeSet<(NonTerminalId, usize)>> = chart
        .sets
        .iter()
        .map(|set| {
            set.iter()
                .filter(|it| chart.next_symbol(it).is_none())
                .map(|it| (grammar.production(it.production).lhs, it.origin))
                .collect()
        })
        .collect();

    if !completed[n].contains(&(grammar.start, 0)) {
        let furthest = (0..=n).rev().find(|&i| !chart.sets[i].is_empty()).unwrap_or(0);
        if furthest == n {
            let last = lattice.tokens[n - 1].span;
            return Err(Diagnostic::error(DiagnosticCode::IncompleteQuery, "the query ends too early")
                .with_span(Span::new(last.end, last.end)));
        }
        let mut expected: Vec<String> = chart.sets[furthest]
            .iter()
            .filter_map(|it| match chart.next_symbol(it) {
                Some(Symbol::Terminal(p)) => Some(p.to_string()),
                _ => None,
            })
            .collect();
        expected.sort();
        expected.dedup();
        let tok = &lattice.tokens[furthest];
        return Err(Diagnostic::error(DiagnosticCode::UnexpectedToken, format!("unexpected '{}'", tok.text))
            .with_span(tok.span)
            .with_note(format!("expected one of: {}", expected.join(", "))));
    }

    let mut forest = Forest {
        grammar,
        terms: &terms,
        lattice,
        completed,
        max: max_trees.max(1),
        memo: BTreeMap::new(),
        active: BTreeSet::new(),
    };
    Ok(forest.trees(grammar.start, 0, n))
}

/// Parses into a single AST, reporting ambiguity instead of choosing.
pub fn parse(lattice: &LexLattice, grammar: &Grammar, source: &str) -> Outcome<QueryAst> {
    let trees = match parse_trees(lattice, grammar, 16) {
        Ok(t) => t,
        Err(d) => return Outcome::fail(vec![d]),
    };
    let mut asts: Vec<QueryAst> = Vec::new();
    for t in &trees {
        match build_ast(t, grammar, source) {
            Ok(a) => {
                if !asts.contains(&a) {
                    asts.push(a);
                }
            }
            Err(d) => return Outcome::fail(vec![d]),
        }
    }
    match asts.len() {
        1 => Outcome::ok(asts.remove(0)),
        _ => {
            let span = trees.first().map(ParseTree::span);
            let mut d = Diagnostic::error(DiagnosticCode::AmbiguousParse, "the query can be read in more than one way");
            if let Some(s) = span {
                d = d.with_span(s);
            }
            for a in asts.iter().take(8) {
                d = d.with_alternative(nlqe_core::Alternative { description: print_ast(a), span: None });
            }
            Outcome::fail(vec![d])
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ast::*;
    use crate::{AstAction, CategoryPattern, GrammarBuilder, Symbol, mvp_grammar, print_ast};
    use nlqe_core::{DiagnosticCode, DomainTerm, Outcome, Span, TermRef};
    use nlqe_lexer::{CategoryKind, Lexicon, classify, tokenize};

    fn lexicon() -> Lexicon {
        let mut lx = Lexicon::english();
        let t = |w: &str, n| DomainTerm { phrase: vec![w.to_string()], term: TermRef(n) };
        lx.add_domain_terms(&[t("orders", 0), t("amount", 1), t("status", 2), t("cancelled", 3), t("city", 4), t("city", 5)]);
        lx
    }
    fn ast(src: &str) -> Outcome<QueryAst> {
        let lattice = classify(tokenize(src).value.unwrap(), &lexicon());
        parse(&lattice, &mvp_grammar(), src)
    }

    #[test]
    fn mvp_grammar_is_valid() {
        assert!(mvp_grammar().validate().is_empty());
    }

    #[test]
    fn full_list_query() {
        let out = ast("show all orders with amount over 100 and status \"cancelled\" sorted by amount desc limit 5");
        assert!(out.diagnostics.is_empty(), "{:?}", out.diagnostics);
        assert_eq!(
            print_ast(&out.value.unwrap()),
            "Query Command
  List
    NounPhrase \"orders\" quantifier=All
      And
        Compare Cmp(Gt)
          Attribute \"amount\"
          Value 100
        Compare Cmp(Eq)
          Attribute \"status\"
          Value \"cancelled\"
      OrderBy Desc
        Attribute \"amount\"
      Limit 5
"
        );
    }

    #[test]
    fn count_with_where_and_known_value() {
        let p = print_ast(&ast("how many orders where status is cancelled").value.unwrap());
        assert!(p.starts_with("Query Question\n  Count\n"), "{p}");
        assert!(p.contains("Value term \"cancelled\""), "{p}");
    }

    #[test]
    fn or_and_not_precedence() {
        let p = print_ast(&ast("show orders with amount over 1 or not status cancelled and amount under 9").value.unwrap());
        assert!(p.contains("      Or\n        Compare Cmp(Gt)\n"), "{p}");
        assert!(p.contains("        And\n          Not\n"), "{p}");
    }

    #[test]
    fn colliding_term_is_one_leaf() {
        let a = ast("show orders with city Lisbon").value.unwrap();
        let Request::List { target } = a.request else { panic!() };
        let Modifier::Condition(Condition::Compare { subject: Operand::Attribute(attr), object, .. }) = &target.modifiers[0] else {
            panic!()
        };
        assert_eq!(attr.path[0].terms, [TermRef(4), TermRef(5)]);
        assert!(matches!(object, Operand::Value(ValueLit::Text { text, .. }) if text == "Lisbon"));
    }

    #[test]
    fn errors() {
        assert_eq!(ast("").diagnostics[0].code, DiagnosticCode::EmptyQuery);
        assert_eq!(ast("   ").diagnostics[0].code, DiagnosticCode::EmptyQuery);
        assert_eq!(ast("show orders with").diagnostics[0].code, DiagnosticCode::IncompleteQuery);
        let d = &ast("show orders sorted amount").diagnostics[0];
        assert_eq!((d.code, d.span), (DiagnosticCode::UnexpectedToken, Some(Span::new(12, 18))));
        assert!(d.notes[0].starts_with("expected one of: "), "{:?}", d.notes);
        assert_eq!(ast("show orders limit 2.5").diagnostics[0].code, DiagnosticCode::InvalidNumber);
    }

    #[test]
    fn ambiguous_grammar_yields_all_trees() {
        // S -> A ; A -> <Content> <Content> | B <Content> ; B -> <Content>
        let mut g = GrammarBuilder::new();
        let (s, a, b) = (g.nonterminal("S"), g.nonterminal("A"), g.nonterminal("B"));
        let content = Symbol::Terminal(CategoryPattern::Kind(CategoryKind::Content));
        g.production(s, vec![Symbol::NonTerminal(a)], AstAction::PassThrough);
        g.production(a, vec![content, content], AstAction::PassThrough);
        g.production(a, vec![Symbol::NonTerminal(b), content], AstAction::PassThrough);
        g.production(b, vec![content], AstAction::PassThrough);
        let grammar = g.build(s).value.unwrap();
        let lattice = classify(tokenize("foo bar").value.unwrap(), &Lexicon::new());
        assert_eq!(parse_trees(&lattice, &grammar, 16).unwrap().len(), 2);
        assert_eq!(parse_trees(&lattice, &grammar, 1).unwrap().len(), 1);
    }
}
