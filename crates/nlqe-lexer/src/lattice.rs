//! Classification of tokens into a lattice of candidate readings.

use nlqe_core::Span;

use crate::{LexCategory, Lexicon, Token, TokenKind};

/// One candidate reading covering `len` tokens starting at token `start`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Reading {
    pub category: LexCategory,
    pub start: usize,
    pub len: usize,
    pub span: Span,
}

/// All readings of a token sequence. Nothing is discarded: ambiguity is
/// resolved later by the grammar, or reported.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LexLattice {
    pub tokens: Vec<Token>,
    /// `readings[i]`: readings starting at token `i`, longest first, then by category.
    pub readings: Vec<Vec<Reading>>,
}

/// Classifies `tokens` with `lexicon`.
pub fn classify(tokens: Vec<Token>, lexicon: &Lexicon) -> LexLattice {
    let mut readings = Vec::with_capacity(tokens.len());
    for i in 0..tokens.len() {
        let mut here = Vec::new();
        let single = |category| Reading { category, start: i, len: 1, span: tokens[i].span };
        match tokens[i].kind {
            TokenKind::Number => here.push(single(LexCategory::Number)),
            TokenKind::Quoted => here.push(single(LexCategory::Literal)),
            TokenKind::Date => here.push(single(LexCategory::Date)),
            TokenKind::Punct => {
                let cats = lexicon.lookup(&[tokens[i].norm.as_str()]);
                if cats.is_empty() {
                    here.push(single(LexCategory::Punctuation));
                }
                here.extend(cats.iter().map(|&c| single(c)));
            }
            TokenKind::Word | TokenKind::Symbol => {
                let mut words: Vec<&str> = Vec::new();
                for j in i..tokens.len().min(i + lexicon.max_phrase_len()) {
                    if !matches!(tokens[j].kind, TokenKind::Word | TokenKind::Symbol) {
                        break;
                    }
                    words.push(&tokens[j].norm);
                    let span = tokens[i].span.to(tokens[j].span);
                    here.extend(
                        lexicon.lookup(&words).iter().map(|&category| Reading { category, start: i, len: words.len(), span }),
                    );
                }
                if here.is_empty() {
                    let fallback =
                        if tokens[i].kind == TokenKind::Word { LexCategory::Content } else { LexCategory::Symbol };
                    here.push(single(fallback));
                }
            }
        }
        here.sort_by(|a, b| b.len.cmp(&a.len).then(a.category.cmp(&b.category)));
        readings.push(here);
    }
    LexLattice { tokens, readings }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{LexCategory, Lexicon, tokenize};
    use nlqe_core::{CompareOp, Direction, DomainTerm, LogicalOp, Relation, Span, TermRef};

    fn lat(src: &str) -> LexLattice {
        classify(tokenize(src).value.unwrap(), &Lexicon::english())
    }
    fn cats(l: &LexLattice, i: usize) -> Vec<(LexCategory, usize)> {
        l.readings[i].iter().map(|r| (r.category, r.len)).collect()
    }

    #[test]
    fn top_has_two_readings() {
        let l = lat("top 5 products");
        assert!(cats(&l, 0).contains(&(LexCategory::Superlative(Direction::Desc), 1)));
        assert!(cats(&l, 0).contains(&(LexCategory::LimitMarker, 1)));
        assert_eq!(cats(&l, 1), [(LexCategory::Number, 1)]);
    }

    #[test]
    fn longest_first_but_all_kept() {
        let l = lat("amount greater than or equal to 100");
        assert_eq!(
            l.readings[1][0],
            Reading { category: LexCategory::Comparison(Relation::Cmp(CompareOp::Gte)), start: 1, len: 5, span: Span::new(7, 31) }
        );
        assert!(cats(&l, 1).contains(&(LexCategory::Comparison(Relation::Cmp(CompareOp::Gt)), 2)));
        let lens: Vec<usize> = l.readings[1].iter().map(|r| r.len).collect();
        assert!(lens.windows(2).all(|w| w[0] >= w[1]));
    }

    #[test]
    fn unknown_word_is_content_and_literals_classified() {
        let l = lat("customers named \"Ana\" since 2026-01-31");
        assert_eq!(cats(&l, 0), [(LexCategory::Content, 1)]);
        assert_eq!(cats(&l, 2), [(LexCategory::Literal, 1)]);
        assert_eq!(cats(&l, 4), [(LexCategory::Date, 1)]);
    }

    #[test]
    fn symbols_and_punctuation() {
        let l = lat("amount >= 5 , x");
        assert_eq!(cats(&l, 1), [(LexCategory::Comparison(Relation::Cmp(CompareOp::Gte)), 1)]);
        assert_eq!(cats(&l, 3), [(LexCategory::Punctuation, 1)]);
        assert!(cats(&lat("not x"), 0).contains(&(LexCategory::Logical(LogicalOp::Not), 1)));
    }

    #[test]
    fn domain_terms_join_builtin_readings() {
        let mut lx = Lexicon::english();
        lx.add_domain_terms(&[
            DomainTerm { phrase: vec!["order".into()], term: TermRef(0) },
            DomainTerm { phrase: vec!["order".into(), "date".into()], term: TermRef(1) },
        ]);
        let l = classify(tokenize("order by order date").value.unwrap(), &lx);
        assert!(cats(&l, 0).contains(&(LexCategory::OrderMarker, 2)));
        assert!(cats(&l, 0).contains(&(LexCategory::Term(TermRef(0)), 1)));
        assert_eq!(l.readings[2][0].category, LexCategory::Term(TermRef(1)));
    }

    #[test]
    fn colliding_domain_phrase_keeps_both_terms() {
        let mut lx = Lexicon::english();
        lx.add_domain_terms(&[
            DomainTerm { phrase: vec!["city".into()], term: TermRef(4) },
            DomainTerm { phrase: vec!["city".into()], term: TermRef(5) },
        ]);
        let l = classify(tokenize("city").value.unwrap(), &lx);
        assert_eq!(cats(&l, 0), [(LexCategory::Term(TermRef(4)), 1), (LexCategory::Term(TermRef(5)), 1)]);
    }

    #[test]
    fn classification_is_deterministic() {
        assert_eq!(lat("top 5 products by total sales"), lat("top 5 products by total sales"));
    }
}
