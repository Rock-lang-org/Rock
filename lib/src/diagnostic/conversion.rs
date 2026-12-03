use super::*;
use crate::lexer::LexerError;
use crate::parser::ParseError;

impl From<ParseError> for Diagnostic {
    fn from(err: ParseError) -> Self {
        match err {
            ParseError::UnexpectedToken(_expected_desc, got_token) => {
                let got_display = if got_token.token_type.to_string().is_empty() {
                    "end of file".to_string()
                } else {
                    format!("'{}'", got_token.token_type.to_string())
                };

                Diagnostic::from_source_parts(
                    format!("Unexpected token: {}", got_display),
                    format!("Unexpected {}", got_display),
                    got_token.span,
                    DiagnosticCode::Parser,
                )
            }
            ParseError::Lexer(LexerError::UnknownToken(c, span)) => Diagnostic::from_source_parts(
                format!("Lexer: Unknown token: {:?}", c),
                "Unknown token".to_string(),
                span,
                DiagnosticCode::Lexer,
            ),
            ParseError::MacroNoCorrespondance {
                macro_name,
                invoc_name,
                invoc_arg,
            } => {
                let mut diagnostic = Diagnostic::from_source_parts(
                    "Macro: Nothing expected this token".to_string(),
                    "For this macro".to_string(),
                    macro_name,
                    DiagnosticCode::Macro,
                );
                diagnostic
                    .secondary
                    .push(DiagnosticLabel::new("In this macro invocation", invoc_name));
                if let Some(invoc_arg) = invoc_arg {
                    diagnostic
                        .secondary
                        .push(DiagnosticLabel::new("With this token", invoc_arg));
                }
                diagnostic
            }
            ParseError::UnexpectedEOF(span) => Diagnostic::from_source_parts(
                "Unexpected end of file".to_string(),
                "Expected more input".to_string(),
                span,
                DiagnosticCode::Parser,
            ),
            ParseError::UnknownFile(file) => Diagnostic::at_location_with_code(
                format!("Unknown file: {:?}", file),
                DiagnosticLocation::File(PathBuf::from(file)),
                DiagnosticCode::File,
            ),
            ParseError::UnexpectedIndent(level, span) => Diagnostic::from_source_parts(
                format!("Unexpected indent level: {level}"),
                "Unexpected indentation".to_string(),
                span,
                DiagnosticCode::Parser,
            ),
            ParseError::ExpectedOneOrMore(span) => Diagnostic::from_source_parts(
                "Expected one or more".to_string(),
                "Expected at least one item".to_string(),
                span,
                DiagnosticCode::Parser,
            ),
            ParseError::Fail => Diagnostic::internal("Parser control-flow error escaped: Fail"),
            ParseError::Backtrack => {
                Diagnostic::internal("Parser control-flow error escaped: Backtrack")
            }
            ParseError::ShortCircuit => {
                Diagnostic::internal("Parser control-flow error escaped: ShortCircuit")
            }
            ParseError::AssertFailed => {
                Diagnostic::internal("Parser control-flow error escaped: AssertFailed")
            }
            ParseError::HardError(msg, span) => {
                Diagnostic::from_source_parts(msg.clone(), msg, span, DiagnosticCode::Parser)
            }
            ParseError::WithContext { context, error } => {
                let mut context_chain = vec![context];
                let mut current = error;
                while let ParseError::WithContext {
                    context: inner_context,
                    error: inner_error,
                } = current.as_ref()
                {
                    context_chain.push(inner_context.clone());
                    current = inner_error.clone();
                }

                let inner_error = *current;
                let mut diagnostic = Diagnostic::from(inner_error);
                diagnostic.message = format!(
                    "{}\n\nParsing context (innermost first):\n{}",
                    diagnostic.message,
                    context_chain
                        .iter()
                        .enumerate()
                        .map(|(index, context)| format!("  {}. {}", index + 1, context))
                        .collect::<Vec<_>>()
                        .join("\n")
                );
                diagnostic.notes.extend(context_chain);
                diagnostic
            }
        }
    }
}
