//! Standardized diagnostics.

use std::fmt;

use crate::Span;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Severity {
    Error,
    Warning,
    Note,
}

impl Severity {
    pub fn as_str(self) -> &'static str {
        match self {
            Severity::Error => "error",
            Severity::Warning => "warning",
            Severity::Note => "note",
        }
    }
}

/// The pipeline stage that produced a diagnostic.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Stage {
    Lexer,
    Parser,
    Semantic,
    Schema,
    Ir,
    Planner,
    Executor,
}

macro_rules! codes {
    ($($variant:ident => $code:literal, $stage:ident;)*) => {
        /// Stable diagnostic codes. Tests assert on these, never on messages.
        #[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
        pub enum DiagnosticCode {
            $($variant,)*
        }

        impl DiagnosticCode {
            pub fn as_str(&self) -> &'static str {
                match self {
                    $(DiagnosticCode::$variant => $code,)*
                }
            }

            pub fn stage(&self) -> Stage {
                match self {
                    $(DiagnosticCode::$variant => Stage::$stage,)*
                }
            }
        }
    };
}

codes! {
    UnterminatedQuote => "NLQ-L001", Lexer;
    InvalidNumber => "NLQ-L002", Lexer;
    InvalidDate => "NLQ-L003", Lexer;
    UnexpectedCharacter => "NLQ-L004", Lexer;
    UndefinedNonTerminal => "NLQ-P001", Parser;
    UnreachableNonTerminal => "NLQ-P002", Parser;
    NonProductiveNonTerminal => "NLQ-P003", Parser;
    EmptyQuery => "NLQ-P004", Parser;
    UnexpectedToken => "NLQ-P005", Parser;
    IncompleteQuery => "NLQ-P006", Parser;
    AmbiguousParse => "NLQ-P007", Parser;
    EmptySchema => "NLQ-S001", Schema;
    DuplicateEntityName => "NLQ-S002", Schema;
    DuplicateFieldName => "NLQ-S003", Schema;
    MissingIdentity => "NLQ-S004", Schema;
    IncompatibleRelationshipTypes => "NLQ-S005", Schema;
    DuplicateRelationshipName => "NLQ-S006", Schema;
    UnknownReference => "NLQ-S007", Schema;
    UnknownColumn => "NLQ-I001", Ir;
    UnboundBinding => "NLQ-I002", Ir;
    DuplicateColumn => "NLQ-I003", Ir;
    ZeroLimit => "NLQ-I004", Ir;
    EmptyConnective => "NLQ-I005", Ir;
    DuplicateBinding => "NLQ-I006", Ir;
    MissingAggregateArgument => "NLQ-I007", Ir;
    Unsupported => "NLQ-M001", Semantic;
    UnknownEntity => "NLQ-M002", Semantic;
    NotAnEntity => "NLQ-M003", Semantic;
    AmbiguousTerm => "NLQ-M004", Semantic;
    TypeMismatch => "NLQ-M005", Semantic;
    UnknownField => "NLQ-M006", Semantic;
    UnknownValue => "NLQ-M007", Semantic;
    UnsupportedPlan => "NLQ-Q001", Planner;
}

impl fmt::Display for DiagnosticCode {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// One candidate interpretation of an ambiguous input.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Alternative {
    pub description: String,
    pub span: Option<Span>,
}

/// A problem, warning or note produced by any stage.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Diagnostic {
    pub code: DiagnosticCode,
    pub severity: Severity,
    pub stage: Stage,
    pub message: String,
    pub span: Option<Span>,
    pub labels: Vec<(Span, String)>,
    pub notes: Vec<String>,
    pub suggestions: Vec<String>,
    /// Non-empty means this diagnostic reports an ambiguity.
    pub alternatives: Vec<Alternative>,
}

impl Diagnostic {
    fn new(code: DiagnosticCode, severity: Severity, message: impl Into<String>) -> Self {
        Diagnostic {
            code,
            severity,
            stage: code.stage(),
            message: message.into(),
            span: None,
            labels: Vec::new(),
            notes: Vec::new(),
            suggestions: Vec::new(),
            alternatives: Vec::new(),
        }
    }

    pub fn error(code: DiagnosticCode, message: impl Into<String>) -> Self {
        Self::new(code, Severity::Error, message)
    }

    pub fn warning(code: DiagnosticCode, message: impl Into<String>) -> Self {
        Self::new(code, Severity::Warning, message)
    }

    pub fn note(code: DiagnosticCode, message: impl Into<String>) -> Self {
        Self::new(code, Severity::Note, message)
    }

    pub fn with_span(mut self, span: Span) -> Self {
        self.span = Some(span);
        self
    }

    pub fn with_label(mut self, span: Span, label: impl Into<String>) -> Self {
        self.labels.push((span, label.into()));
        self
    }

    pub fn with_note(mut self, note: impl Into<String>) -> Self {
        self.notes.push(note.into());
        self
    }

    pub fn with_suggestion(mut self, suggestion: impl Into<String>) -> Self {
        self.suggestions.push(suggestion.into());
        self
    }

    pub fn with_alternative(mut self, alternative: Alternative) -> Self {
        self.alternatives.push(alternative);
        self
    }

    pub fn is_error(&self) -> bool {
        self.severity == Severity::Error
    }

    pub fn is_ambiguity(&self) -> bool {
        !self.alternatives.is_empty()
    }

    /// Renders the diagnostic with the offending part of `source` underlined.
    pub fn render(&self, source: &str) -> String {
        let mut out = format!("{self}\n");
        if let Some(span) = self.span {
            let start = span.start.min(source.len());
            let line_start = source[..start].rfind('\n').map_or(0, |i| i + 1);
            let line_end = source[start..].find('\n').map_or(source.len(), |i| start + i);
            let line = &source[line_start..line_end];
            let pad = source[line_start..start].chars().count();
            let end = span.end.clamp(start, line_end);
            let carets = source[start..end].chars().count().max(1);
            out.push_str(&format!("  | {line}\n  | {}{}\n", " ".repeat(pad), "^".repeat(carets)));
        }
        for note in &self.notes {
            out.push_str(&format!("  = note: {note}\n"));
        }
        for s in &self.suggestions {
            out.push_str(&format!("  = help: {s}\n"));
        }
        for a in &self.alternatives {
            out.push_str(&format!("  - {}\n", a.description));
        }
        out
    }
}

impl fmt::Display for Diagnostic {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}[{}]: {}", self.severity.as_str(), self.code, self.message)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Span;

    #[test]
    fn render_underlines_span_by_chars() {
        let src = "customers in São Paulo \"x";
        let start = src.find('"').unwrap();
        let d = Diagnostic::error(DiagnosticCode::UnterminatedQuote, "unterminated quoted string")
            .with_span(Span::new(start, src.len()))
            .with_note("close the string with \"")
            .with_suggestion("add a closing quote");
        let expected = format!(
            "error[NLQ-L001]: unterminated quoted string\n  | {src}\n  | {}^^\n  = note: close the string with \"\n  = help: add a closing quote\n",
            " ".repeat(23)
        );
        assert_eq!(d.render(src), expected);
    }

    #[test]
    fn render_without_span_and_with_alternatives() {
        let d = Diagnostic::warning(DiagnosticCode::AmbiguousTerm, "ambiguous")
            .with_alternative(Alternative { description: "a".into(), span: None })
            .with_alternative(Alternative { description: "b".into(), span: None });
        assert_eq!(d.render("x"), "warning[NLQ-M004]: ambiguous\n  - a\n  - b\n");
        assert_eq!(d.to_string(), "warning[NLQ-M004]: ambiguous");
    }

    #[test]
    fn render_empty_span_gets_one_caret() {
        let d = Diagnostic::error(DiagnosticCode::IncompleteQuery, "incomplete").with_span(Span::new(4, 4));
        assert_eq!(d.render("show"), "error[NLQ-P006]: incomplete\n  | show\n  |     ^\n");
    }

    #[test]
    fn alternatives_make_ambiguity() {
        let d = Diagnostic::error(DiagnosticCode::Unsupported, "x")
            .with_alternative(Alternative { description: "a".into(), span: None });
        assert!(d.is_ambiguity());
        assert_eq!(d.stage, Stage::Semantic);
        assert_eq!(DiagnosticCode::ZeroLimit.as_str(), "NLQ-I004");
        assert_eq!(DiagnosticCode::UnsupportedPlan.stage(), Stage::Planner);
    }
}
