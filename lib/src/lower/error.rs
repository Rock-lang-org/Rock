//! Resolution error types

use crate::diagnostic::DiagnosticCode;
use crate::diagnostic::DiagnosticLabel;
use crate::lexer::Span;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ResolveErrorKind {
    Source,
    NonSource,
}

/// A resolution error whose origin is explicit.
#[derive(Debug, Clone)]
pub struct ResolveError {
    pub message: String,
    origin: ResolveErrorOrigin,
    pub code: DiagnosticCode,
    pub labels: Vec<DiagnosticLabel>,
    pub(crate) help: Option<String>,
    /// A method receiver no caller fixed; usually a consequence of another error.
    undetermined_receiver: bool,
    /// The receiver variable and method of an undetermined receiver, so the
    /// error can later name callers that fix it with conflicting types.
    unfixed_receiver: Option<UnfixedReceiver>,
}

/// The receiver of a method call whose type nothing fixed.
#[derive(Debug, Clone)]
pub(crate) struct UnfixedReceiver {
    pub var: crate::ids::TypeVarId,
    pub method: String,
    /// The receiver is the result of `calls` calls of a value whose type is
    /// the variable `base` (`make!.area!`): `(base, calls)`.
    pub called: Option<(crate::ids::TypeVarId, usize)>,
}

#[derive(Debug, Clone)]
enum ResolveErrorOrigin {
    Source(Span),
    NonSource,
}

impl ResolveError {
    /// Create a source error at the operation that caused it.
    pub fn with_span(message: String, span: Span) -> Self {
        Self::with_span_code(message, span, DiagnosticCode::Resolve)
    }

    pub fn with_span_code(message: String, span: Span, code: DiagnosticCode) -> Self {
        Self {
            message,
            origin: ResolveErrorOrigin::Source(span),
            code,
            labels: Vec::new(),
            help: None,
            undetermined_receiver: false,
            unfixed_receiver: None,
        }
    }

    pub fn with_span_and_labels(message: String, span: Span, labels: Vec<DiagnosticLabel>) -> Self {
        Self {
            message,
            origin: ResolveErrorOrigin::Source(span),
            code: DiagnosticCode::Resolve,
            labels,
            help: None,
            undetermined_receiver: false,
            unfixed_receiver: None,
        }
    }

    /// A method call whose receiver type nothing fixed.
    pub fn undetermined_receiver(message: String, span: Span) -> Self {
        Self {
            undetermined_receiver: true,
            ..Self::with_span_code(message, span, DiagnosticCode::Type)
        }
    }

    /// A method call whose receiver type variable nothing fixed.
    pub(crate) fn undetermined_receiver_of(
        message: String,
        span: Span,
        receiver: UnfixedReceiver,
    ) -> Self {
        Self {
            unfixed_receiver: Some(receiver),
            ..Self::undetermined_receiver(message, span)
        }
    }

    pub(crate) fn unfixed_receiver(&self) -> Option<&UnfixedReceiver> {
        self.unfixed_receiver.as_ref()
    }

    /// Marks an error as caused by a receiver type nothing fixed.
    pub fn into_undetermined_receiver(mut self) -> Self {
        self.undetermined_receiver = true;
        self
    }

    pub fn is_undetermined_receiver(&self) -> bool {
        self.undetermined_receiver
    }

    /// Create an error that is not attributable to a source range.
    pub fn non_source(message: String) -> Self {
        Self::non_source_code(message, DiagnosticCode::Internal)
    }

    pub fn non_source_code(message: String, code: DiagnosticCode) -> Self {
        Self {
            message,
            origin: ResolveErrorOrigin::NonSource,
            code,
            labels: Vec::new(),
            help: None,
            undetermined_receiver: false,
            unfixed_receiver: None,
        }
    }

    pub fn from_optional_span(message: String, span: Option<Span>) -> Self {
        Self::from_optional_span_code(message, span, DiagnosticCode::Resolve)
    }

    pub fn from_optional_span_code(
        message: String,
        span: Option<Span>,
        code: DiagnosticCode,
    ) -> Self {
        match span {
            Some(span) => Self::with_span_code(message, span, code),
            None => Self::non_source_code(message, code),
        }
    }

    pub fn span(&self) -> Option<Span> {
        match &self.origin {
            ResolveErrorOrigin::Source(span) => Some(span.clone()),
            ResolveErrorOrigin::NonSource => None,
        }
    }

    pub fn kind(&self) -> ResolveErrorKind {
        match &self.origin {
            ResolveErrorOrigin::Source(_) => ResolveErrorKind::Source,
            ResolveErrorOrigin::NonSource => ResolveErrorKind::NonSource,
        }
    }
}

impl std::fmt::Display for ResolveError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.message)
    }
}

#[cfg(test)]
mod tests;
