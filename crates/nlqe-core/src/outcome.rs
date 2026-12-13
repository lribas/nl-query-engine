//! Stage results: an optional value plus diagnostics.

use crate::Diagnostic;

/// What every stage returns: a value (possibly with warnings) or diagnostics.
///
/// Invariant: `value == None` implies at least one error diagnostic.
#[derive(Debug, Clone, PartialEq)]
pub struct Outcome<T> {
    pub value: Option<T>,
    pub diagnostics: Vec<Diagnostic>,
}

impl<T> Outcome<T> {
    pub fn ok(value: T) -> Self {
        Outcome { value: Some(value), diagnostics: Vec::new() }
    }

    pub fn ok_with(value: T, diagnostics: Vec<Diagnostic>) -> Self {
        Outcome { value: Some(value), diagnostics }
    }

    /// A failed outcome. Panics unless `diagnostics` contains an error.
    pub fn fail(diagnostics: Vec<Diagnostic>) -> Self {
        assert!(
            diagnostics.iter().any(Diagnostic::is_error),
            "Outcome::fail requires at least one error diagnostic"
        );
        Outcome { value: None, diagnostics }
    }

    /// `ok_with` when no diagnostic is an error, otherwise `fail`.
    pub fn from_parts(value: T, diagnostics: Vec<Diagnostic>) -> Self {
        if diagnostics.iter().any(Diagnostic::is_error) {
            Self::fail(diagnostics)
        } else {
            Self::ok_with(value, diagnostics)
        }
    }

    pub fn has_errors(&self) -> bool {
        self.diagnostics.iter().any(Diagnostic::is_error)
    }

    pub fn map<U>(self, f: impl FnOnce(T) -> U) -> Outcome<U> {
        Outcome { value: self.value.map(f), diagnostics: self.diagnostics }
    }

    pub fn into_result(self) -> Result<(T, Vec<Diagnostic>), Vec<Diagnostic>> {
        match self.value {
            Some(v) => Ok((v, self.diagnostics)),
            None => Err(self.diagnostics),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Diagnostic, DiagnosticCode};

    #[test]
    #[should_panic]
    fn fail_requires_error() {
        Outcome::<()>::fail(vec![Diagnostic::warning(DiagnosticCode::Unsupported, "w")]);
    }

    #[test]
    fn ok_with_keeps_warnings() {
        let o = Outcome::ok_with(1, vec![Diagnostic::warning(DiagnosticCode::Unsupported, "w")]);
        assert!(!o.has_errors());
        assert_eq!(o.map(|v| v + 1).value, Some(2));
    }

    #[test]
    fn into_result() {
        assert!(Outcome::ok(1).into_result().is_ok());
        let e = Outcome::<i32>::fail(vec![Diagnostic::error(DiagnosticCode::Unsupported, "e")]);
        assert_eq!(e.into_result().unwrap_err().len(), 1);
    }
}
