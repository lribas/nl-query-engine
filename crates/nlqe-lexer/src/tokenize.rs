//! Splits input text into normalized tokens.

use nlqe_core::{Date, Diagnostic, DiagnosticCode, Outcome, Span};

use crate::{Token, TokenKind};

/// Tokenizes `input`.
///
/// Always returns `Some(tokens)`: lexical errors are reported as diagnostics
/// alongside the tokens (the bad character is skipped, an unterminated quote
/// runs to the end of input), so later stages can still be inspected. Callers
/// must check [`Outcome::has_errors`] before trusting the result.
pub fn tokenize(input: &str) -> Outcome<Vec<Token>> {
    let mut lx = Lexer { src: input, chars: input.char_indices().collect(), pos: 0, tokens: Vec::new(), diags: Vec::new() };
    lx.run();
    Outcome { value: Some(lx.tokens), diagnostics: lx.diags }
}

struct Lexer<'a> {
    src: &'a str,
    chars: Vec<(usize, char)>,
    pos: usize,
    tokens: Vec<Token>,
    diags: Vec<Diagnostic>,
}

impl Lexer<'_> {
    fn ch(&self, i: usize) -> Option<char> {
        self.chars.get(i).map(|&(_, c)| c)
    }

    fn offset(&self, i: usize) -> usize {
        self.chars.get(i).map_or(self.src.len(), |&(o, _)| o)
    }

    fn push(&mut self, kind: TokenKind, from: usize, to: usize, norm: String) {
        let span = Span::new(self.offset(from), self.offset(to));
        self.tokens.push(Token { kind, text: self.src[span.start..span.end].to_string(), norm, span });
    }

    fn digits_at(&self, from: usize, n: usize) -> bool {
        (from..from + n).all(|i| self.ch(i).is_some_and(|c| c.is_ascii_digit()))
    }

    fn only_whitespace_after(&self, i: usize) -> bool {
        self.chars[i + 1..].iter().all(|&(_, c)| c.is_whitespace())
    }

    fn run(&mut self) {
        while let Some(c) = self.ch(self.pos) {
            let start = self.pos;
            if c.is_whitespace() {
                self.pos += 1;
            } else if c.is_alphabetic() {
                self.word();
            } else if c.is_ascii_digit() {
                self.number_or_date();
            } else if c == '"' {
                self.quoted();
            } else if matches!(c, '>' | '<' | '=' | '!') && self.symbol() {
            } else if matches!(c, ',' | '(' | ')' | ';' | ':') {
                self.pos += 1;
                self.push(TokenKind::Punct, start, self.pos, c.to_string());
            } else if matches!(c, '?' | '.' | '!') && self.only_whitespace_after(start) {
                self.pos += 1;
            } else {
                self.pos += 1;
                let span = Span::new(self.offset(start), self.offset(self.pos));
                self.diags.push(
                    Diagnostic::error(DiagnosticCode::UnexpectedCharacter, format!("unexpected character '{c}'"))
                        .with_span(span),
                );
            }
        }
    }

    fn word(&mut self) {
        let start = self.pos;
        self.pos += 1;
        while let Some(c) = self.ch(self.pos) {
            let joiner = matches!(c, '-' | '\'' | '’') && self.ch(self.pos + 1).is_some_and(char::is_alphabetic);
            if c.is_alphanumeric() || joiner {
                self.pos += if joiner { 2 } else { 1 };
            } else {
                break;
            }
        }
        let end = self.pos;
        // Split a trailing possessive `'s` into its own token.
        let possessive = end - start >= 3
            && matches!(self.ch(end - 2), Some('\'' | '’'))
            && matches!(self.ch(end - 1), Some('s' | 'S'));
        let word_end = if possessive { end - 2 } else { end };
        let text = &self.src[self.offset(start)..self.offset(word_end)];
        self.push(TokenKind::Word, start, word_end, text.to_lowercase());
        if possessive {
            self.push(TokenKind::Word, word_end, end, "'s".to_string());
        }
    }

    fn number_or_date(&mut self) {
        let start = self.pos;
        let is_date = self.digits_at(start, 4)
            && self.ch(start + 4) == Some('-')
            && self.digits_at(start + 5, 2)
            && self.ch(start + 7) == Some('-')
            && self.digits_at(start + 8, 2)
            && !self.ch(start + 10).is_some_and(|c| c.is_ascii_digit());
        if is_date {
            self.pos += 10;
            let text = self.src[self.offset(start)..self.offset(self.pos)].to_string();
            if Date::parse_iso(&text).is_none() {
                let span = Span::new(self.offset(start), self.offset(self.pos));
                self.diags.push(
                    Diagnostic::error(DiagnosticCode::InvalidDate, format!("'{text}' is not a valid calendar date"))
                        .with_span(span),
                );
            }
            self.push(TokenKind::Date, start, self.pos, text);
            return;
        }
        let mut norm = String::new();
        while let Some(c) = self.ch(self.pos).filter(char::is_ascii_digit) {
            norm.push(c);
            self.pos += 1;
        }
        // Thousands groups: ",ddd" not followed by another digit.
        while self.ch(self.pos) == Some(',')
            && self.digits_at(self.pos + 1, 3)
            && !self.ch(self.pos + 4).is_some_and(|c| c.is_ascii_digit())
        {
            for i in 1..=3 {
                norm.push(self.ch(self.pos + i).unwrap_or_default());
            }
            self.pos += 4;
        }
        if self.ch(self.pos) == Some('.') && self.digits_at(self.pos + 1, 1) {
            norm.push('.');
            self.pos += 1;
            while let Some(c) = self.ch(self.pos).filter(char::is_ascii_digit) {
                norm.push(c);
                self.pos += 1;
            }
        }
        self.push(TokenKind::Number, start, self.pos, norm);
    }

    fn quoted(&mut self) {
        let start = self.pos;
        self.pos += 1;
        while self.ch(self.pos).is_some_and(|c| c != '"') {
            self.pos += 1;
        }
        let inner = self.src[self.offset(start + 1)..self.offset(self.pos)].to_string();
        if self.ch(self.pos) == Some('"') {
            self.pos += 1;
        } else {
            let span = Span::new(self.offset(start), self.src.len());
            self.diags.push(
                Diagnostic::error(DiagnosticCode::UnterminatedQuote, "unterminated quoted string")
                    .with_span(span)
                    .with_suggestion("add a closing \""),
            );
        }
        self.push(TokenKind::Quoted, start, self.pos, inner);
    }

    /// Consumes a comparison symbol; returns false if none starts here.
    fn symbol(&mut self) -> bool {
        let start = self.pos;
        let two: String = [self.ch(start), self.ch(start + 1)].iter().flatten().collect();
        let len = if matches!(two.as_str(), ">=" | "<=" | "!=") {
            2
        } else if matches!(self.ch(start), Some('>' | '<' | '=')) {
            1
        } else {
            return false;
        };
        self.pos += len;
        let text = self.src[self.offset(start)..self.offset(self.pos)].to_string();
        self.push(TokenKind::Symbol, start, self.pos, text);
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Token, TokenKind};
    use nlqe_core::{DiagnosticCode, Span};

    fn norms_of(toks: &[Token]) -> Vec<String> {
        toks.iter().map(|t| t.norm.clone()).collect()
    }
    fn norms(s: &str) -> Vec<String> {
        norms_of(&tokenize(s).value.unwrap())
    }
    fn kinds(s: &str) -> Vec<TokenKind> {
        tokenize(s).value.unwrap().iter().map(|t| t.kind).collect()
    }

    #[test]
    fn basic_sentence() {
        assert_eq!(norms("Show ALL customers in Lisbon?"), ["show", "all", "customers", "in", "lisbon"]);
        assert_eq!(kinds("show 5"), [TokenKind::Word, TokenKind::Number]);
    }

    #[test]
    fn spans_on_non_ascii() {
        let src = "customers in São Paulo";
        let toks = tokenize(src).value.unwrap();
        assert_eq!(&src[toks[2].span.start..toks[2].span.end], "São");
        assert_eq!(&src[toks[3].span.start..toks[3].span.end], "Paulo");
        assert_eq!(toks[2].text, "São");
        assert_eq!(toks[2].norm, "são");
    }

    #[test]
    fn empty_inputs() {
        for s in ["", "   ", "?", " . "] {
            let o = tokenize(s);
            assert!(o.diagnostics.is_empty(), "{s:?}");
            assert!(o.value.unwrap().is_empty(), "{s:?}");
        }
    }

    #[test]
    fn numbers_and_commas() {
        assert_eq!(norms("1,000.50"), ["1000.50"]);
        assert_eq!(norms("1,000,000"), ["1000000"]);
        assert_eq!(norms("1,2"), ["1", ",", "2"]);
        assert_eq!(norms("10,00"), ["10", ",", "00"]);
        assert_eq!(norms("1,0000"), ["1", ",", "0000"]);
        assert_eq!(norms("over 100."), ["over", "100"]);
        assert_eq!(norms("3.5"), ["3.5"]);
    }

    #[test]
    fn dates() {
        assert_eq!(kinds("2026-01-31"), [TokenKind::Date]);
        let o = tokenize("since 2026-02-30");
        assert_eq!(o.diagnostics[0].code, DiagnosticCode::InvalidDate);
        assert_eq!(o.diagnostics[0].span, Some(Span::new(6, 16)));
        assert_eq!(o.value.unwrap()[1].kind, TokenKind::Date);
    }

    #[test]
    fn quoted_keeps_case_and_unterminated_errors() {
        let toks = tokenize("named \"Ana Lima\"").value.unwrap();
        assert_eq!((toks[1].kind, toks[1].norm.as_str()), (TokenKind::Quoted, "Ana Lima"));
        assert_eq!(toks[1].span, Span::new(6, 16));
        let o = tokenize("named \"Ana");
        assert_eq!(o.diagnostics[0].code, DiagnosticCode::UnterminatedQuote);
        assert_eq!(o.value.unwrap()[1].norm, "Ana");
    }

    #[test]
    fn symbols_possessive_and_contractions() {
        assert_eq!(norms("amount >= 100"), ["amount", ">=", "100"]);
        assert_eq!(norms("a>b"), ["a", ">", "b"]);
        assert_eq!(norms("customer's city"), ["customer", "'s", "city"]);
        assert_eq!(norms("customer’s city"), ["customer", "'s", "city"]);
        assert_eq!(norms("don't e-mail"), ["don't", "e-mail"]);
        assert_eq!(kinds("(a, b)"), [TokenKind::Punct, TokenKind::Word, TokenKind::Punct, TokenKind::Word, TokenKind::Punct]);
    }

    #[test]
    fn unexpected_char_reported_and_skipped() {
        let o = tokenize("price @ 5");
        assert_eq!(o.diagnostics[0].code, DiagnosticCode::UnexpectedCharacter);
        assert_eq!(o.diagnostics[0].span, Some(Span::new(6, 7)));
        assert_eq!(norms_of(&o.value.unwrap()), ["price", "5"]);
        assert_eq!(tokenize("a ? b").diagnostics[0].code, DiagnosticCode::UnexpectedCharacter);
    }
}
