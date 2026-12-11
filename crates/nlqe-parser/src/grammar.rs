//! Context-free grammar over lexical categories, represented as data.

use std::collections::BTreeSet;
use std::fmt;

use nlqe_core::{Diagnostic, DiagnosticCode, Outcome};
use nlqe_lexer::{CategoryKind, LexCategory};

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct NonTerminalId(pub u32);

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ProductionId(pub u32);

/// What a terminal symbol matches.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum CategoryPattern {
    /// Exactly this category, payload included.
    Exact(LexCategory),
    /// Any category of this kind.
    Kind(CategoryKind),
}

impl CategoryPattern {
    pub fn matches(&self, cat: &LexCategory) -> bool {
        match self {
            CategoryPattern::Exact(c) => c == cat,
            CategoryPattern::Kind(k) => cat.kind() == *k,
        }
    }
}

impl fmt::Display for CategoryPattern {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            CategoryPattern::Exact(c) => write!(f, "<{c:?}>"),
            CategoryPattern::Kind(k) => write!(f, "<{k:?}>"),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Symbol {
    Terminal(CategoryPattern),
    NonTerminal(NonTerminalId),
}

impl fmt::Display for Symbol {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Symbol::Terminal(p) => p.fmt(f),
            Symbol::NonTerminal(n) => write!(f, "#{}", n.0),
        }
    }
}

/// The AST node a completed production builds. Closed, so grammars stay printable.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum AstAction {
    PassThrough,
    Query,
    ListRequest,
    CountRequest,
    MeasureRequest,
    NounPhrase,
    TermPhrase,
    AttributePhrase,
    MeasurePhrase,
    Prepositional,
    Adjective,
    ConditionModifier,
    Compare,
    TemporalCondition,
    And,
    Or,
    Not,
    Grouping,
    Ordering,
    Limit,
    ValueLiteral,
    Temporal,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Production {
    pub id: ProductionId,
    pub lhs: NonTerminalId,
    pub rhs: Vec<Symbol>,
    pub action: AstAction,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Grammar {
    pub start: NonTerminalId,
    pub nonterminals: Vec<String>,
    pub productions: Vec<Production>,
}

impl Grammar {
    pub fn name(&self, n: NonTerminalId) -> &str {
        &self.nonterminals[n.0 as usize]
    }

    pub fn production(&self, id: ProductionId) -> &Production {
        &self.productions[id.0 as usize]
    }

    pub fn productions_for(&self, lhs: NonTerminalId) -> impl Iterator<Item = &Production> {
        self.productions.iter().filter(move |p| p.lhs == lhs)
    }

    /// Reports undefined (P001), unreachable (P002) and non-productive (P003) nonterminals.
    pub fn validate(&self) -> Vec<Diagnostic> {
        let n = self.nonterminals.len();
        let defined: BTreeSet<u32> = self.productions.iter().map(|p| p.lhs.0).collect();

        let mut reachable = BTreeSet::from([self.start.0]);
        let mut stack = vec![self.start];
        while let Some(nt) = stack.pop() {
            for p in self.productions_for(nt) {
                for s in &p.rhs {
                    if let Symbol::NonTerminal(c) = s
                        && reachable.insert(c.0)
                    {
                        stack.push(*c);
                    }
                }
            }
        }

        let mut productive = BTreeSet::new();
        loop {
            let before = productive.len();
            for p in &self.productions {
                let ok = p.rhs.iter().all(|s| match s {
                    Symbol::Terminal(_) => true,
                    Symbol::NonTerminal(c) => productive.contains(&c.0),
                });
                if ok {
                    productive.insert(p.lhs.0);
                }
            }
            if productive.len() == before {
                break;
            }
        }

        let mut diags = Vec::new();
        let err = |code, what: &str, i: u32| {
            Diagnostic::error(code, format!("nonterminal '{}' is {what}", self.nonterminals[i as usize]))
        };
        for i in 0..n as u32 {
            if !defined.contains(&i) {
                diags.push(err(DiagnosticCode::UndefinedNonTerminal, "used but has no production", i));
            }
        }
        for i in 0..n as u32 {
            if !reachable.contains(&i) {
                diags.push(err(DiagnosticCode::UnreachableNonTerminal, "not reachable from the start symbol", i));
            }
        }
        for i in 0..n as u32 {
            if defined.contains(&i) && !productive.contains(&i) {
                diags.push(err(DiagnosticCode::NonProductiveNonTerminal, "unable to derive any input", i));
            }
        }
        diags
    }
}

impl fmt::Display for Grammar {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        for p in &self.productions {
            write!(f, "{} ->", self.name(p.lhs))?;
            if p.rhs.is_empty() {
                write!(f, " ε")?;
            }
            for s in &p.rhs {
                match s {
                    Symbol::Terminal(t) => write!(f, " {t}")?,
                    Symbol::NonTerminal(n) => write!(f, " {}", self.name(*n))?,
                }
            }
            writeln!(f, " [{:?}]", p.action)?;
        }
        Ok(())
    }
}

#[derive(Debug, Default)]
pub struct GrammarBuilder {
    nonterminals: Vec<String>,
    productions: Vec<Production>,
}

impl GrammarBuilder {
    pub fn new() -> Self {
        Self::default()
    }

    /// Returns the id for `name`, creating it on first use.
    pub fn nonterminal(&mut self, name: &str) -> NonTerminalId {
        if let Some(i) = self.nonterminals.iter().position(|n| n == name) {
            return NonTerminalId(i as u32);
        }
        self.nonterminals.push(name.to_string());
        NonTerminalId(self.nonterminals.len() as u32 - 1)
    }

    pub fn production(&mut self, lhs: NonTerminalId, rhs: Vec<Symbol>, action: AstAction) -> ProductionId {
        let id = ProductionId(self.productions.len() as u32);
        self.productions.push(Production { id, lhs, rhs, action });
        id
    }

    /// Builds and validates; the grammar is returned only if it is valid.
    pub fn build(self, start: NonTerminalId) -> Outcome<Grammar> {
        let g = Grammar { start, nonterminals: self.nonterminals, productions: self.productions };
        let diags = g.validate();
        Outcome::from_parts(g, diags)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use nlqe_core::{CompareOp, DiagnosticCode, Relation};
    use nlqe_lexer::{CategoryKind, LexCategory};

    #[test]
    fn sample_grammar_validates_and_prints() {
        let mut g = GrammarBuilder::new();
        let q = g.nonterminal("Query");
        let np = g.nonterminal("NounPhrase");
        g.production(q, vec![Symbol::Terminal(CategoryPattern::Kind(CategoryKind::Command)), Symbol::NonTerminal(np)], AstAction::ListRequest);
        g.production(np, vec![Symbol::Terminal(CategoryPattern::Kind(CategoryKind::Term))], AstAction::NounPhrase);
        g.production(np, vec![], AstAction::PassThrough);
        let out = g.build(q);
        assert!(out.diagnostics.is_empty());
        let grammar = out.value.unwrap();
        assert_eq!(
            grammar.to_string(),
            "Query -> <Command> NounPhrase [ListRequest]\nNounPhrase -> <Term> [NounPhrase]\nNounPhrase -> ε [PassThrough]\n"
        );
        assert_eq!(grammar.productions_for(np).count(), 2);
    }

    #[test]
    fn reports_undefined_unreachable_nonproductive() {
        let mut g = GrammarBuilder::new();
        let q = g.nonterminal("Query");
        let a = g.nonterminal("Undefined");
        let b = g.nonterminal("Orphan");
        let c = g.nonterminal("Loop");
        g.production(q, vec![Symbol::NonTerminal(a)], AstAction::Query);
        g.production(q, vec![Symbol::NonTerminal(c)], AstAction::Query);
        g.production(q, vec![Symbol::Terminal(CategoryPattern::Kind(CategoryKind::Content))], AstAction::Query);
        g.production(b, vec![Symbol::Terminal(CategoryPattern::Kind(CategoryKind::Content))], AstAction::PassThrough);
        g.production(c, vec![Symbol::NonTerminal(c)], AstAction::PassThrough);
        let out = g.build(q);
        assert!(out.value.is_none());
        let codes: Vec<_> = out.diagnostics.iter().map(|d| d.code).collect();
        assert_eq!(
            codes,
            [DiagnosticCode::UndefinedNonTerminal, DiagnosticCode::UnreachableNonTerminal, DiagnosticCode::NonProductiveNonTerminal]
        );
        assert!(out.diagnostics[2].message.contains("Loop"));
    }

    #[test]
    fn pattern_matching() {
        let gt = LexCategory::Comparison(Relation::Cmp(CompareOp::Gt));
        assert!(CategoryPattern::Kind(CategoryKind::Comparison).matches(&gt));
        assert!(CategoryPattern::Exact(gt).matches(&gt));
        assert!(!CategoryPattern::Exact(LexCategory::Comparison(Relation::Cmp(CompareOp::Lt))).matches(&gt));
        assert_eq!(Symbol::Terminal(CategoryPattern::Exact(gt)).to_string(), "<Comparison(Cmp(Gt))>");
    }
}
