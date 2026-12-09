use crate::{
    lexer::{Span, Token, TokenType},
    Config,
};

mod and;
mod delimited;
mod fns;
mod followed;
mod indented;
mod iresult;
mod many;
mod map;
mod not;
mod opt;
mod or;
mod parse_error;
mod parser_trait;
mod preceded;
mod separated;
mod token_type;
mod tuples;

#[cfg(test)]
pub(crate) mod tests;

pub use and::*;
pub use delimited::*;
pub use followed::*;
pub use indented::*;
pub use iresult::*;
pub use many::*;
pub use map::*;
pub use not::*;
pub use opt::*;
pub use or::*;
pub use parse_error::*;
pub use parser_trait::*;
pub use preceded::*;
pub use separated::*;
pub use token_type::{keyword, op, stuck_op, StaticToken};

pub type Input<'a> = ParseCtx<'a>;

use std::cell::RefCell;

/// Tracks the furthest (best) parse error observed during a single parse.
///
/// Owned explicitly by the parse driver so parses are cleanly re-entrant and
/// cannot interfere with one another through global or thread-local state.
#[derive(Debug, Default)]
pub struct ParseErrorTracker {
    best: RefCell<Option<ParseError>>,
}

impl ParseErrorTracker {
    pub fn new() -> Self {
        Self {
            best: RefCell::new(None),
        }
    }

    /// Record an error if it beats the furthest error seen so far.
    pub fn track(&self, error: &ParseError) {
        // Most failures lose to the best error so far; only clone a winner.
        let mut best = self.best.borrow_mut();
        if best.as_ref().is_none_or(|prev| prev.prefers(error)) {
            *best = Some(error.clone());
        }
    }

    /// Return the best error seen so far, or `fallback` if it is better.
    pub fn best_error(&self, fallback: ParseError) -> ParseError {
        self.best
            .borrow()
            .as_ref()
            .map(|e| e.clone().choose_better(fallback.clone()))
            .unwrap_or(fallback)
    }
}

/// Whether expression parsing is currently inside a call argument list.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ArgumentListMode {
    #[default]
    None,
    Multiline,
    Inline,
}

impl ArgumentListMode {
    pub fn is_inside(self) -> bool {
        !matches!(self, Self::None)
    }

    pub fn is_inline(self) -> bool {
        matches!(self, Self::Inline)
    }
}

/// Expression-layout context threaded through `ParseCtx`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ExprContext {
    pub arg_list: ArgumentListMode,
    pub disallow_multiline_fn_call: bool,
    /// Disallow multiline operator continuations (e.g., in single-line function bodies).
    pub disallow_multiline_operators: bool,
    pub after_multiline_dot: bool,
    pub infix_continuation_indent: Option<usize>,
    /// Chain indent of the call enclosing a same-line lambda body passed as an
    /// inline argument. Multiline dots at or below it continue that call's
    /// chain, so the lambda body must not consume them.
    pub lambda_body_chain_indent: Option<usize>,
}

/// Controls whether integer literals are accepted as const-generic type arguments.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum LiteralTypeArgMode {
    /// Normal type positions: integer literals are valid literal type arguments.
    #[default]
    Allow,
    /// Expression-ambiguous type positions (e.g. cast targets): numbers stay expressions.
    Disallow,
    /// Parenthesized path heads (e.g. `(Buf I64, 3)::new`): numbers are rejected initially,
    /// but a number immediately following a comma is accepted as a literal type argument.
    OnlyAfterComma,
}

impl LiteralTypeArgMode {
    pub fn allows_literal(self) -> bool {
        matches!(self, Self::Allow)
    }
}

#[derive(Clone, Debug)]
pub struct ParseCtx<'a> {
    pub tokens: &'a [Token],
    pub previous_token_end: Option<usize>,
    pub eof_location: Option<(&'a crate::lexer::SourcePath, usize)>,
    pub indent_level: usize,
    pub config: &'a Config,
    pub indent_step: usize,
    // Borrowed from the token stream so parser contexts remain cheap Copy values;
    // ParseError takes an owned clone when the error escapes the parser.
    pub invalid_indent: Option<(u8, &'a Span)>,
    pub error_tracker: Option<&'a ParseErrorTracker>,
    /// Report token mismatches as `ParseError::Backtrack` instead of building
    /// diagnostics. Set only by `parse_tokens`, which re-parses on failure.
    pub fast_errors: bool,
    pub expr_ctx: ExprContext,
    pub type_arg_mode: LiteralTypeArgMode,
}

/// Runs `parser` over `tokens` and returns how many tokens it consumed.
///
/// Backtracking discards nearly every error, so the first pass uses
/// allocation-free errors. Only a failed parse runs again with full
/// diagnostics and the best-error tracker.
///
/// Both passes must accept the same input with the same result. Parsers may
/// therefore branch only on error kinds both modes produce alike (`HardError`,
/// `Fail`, `ShortCircuit`), never on token-mismatch details. Fast-mode
/// shortcuts (`ParseCtx::fast_errors`) such as leading-token dispatch must
/// only skip work whose outcome is already known; the diagnostic pass keeps
/// the full combinator chains so its tracked errors are unchanged.
pub fn parse_tokens<T>(
    tokens: &[Token],
    config: &Config,
    mut parser: impl for<'a> FnMut(ParseCtx<'a>) -> IResult<'a, T>,
) -> Result<(usize, T), ParseError> {
    let ctx = ParseCtx::from(tokens, config);
    let fast = ParseCtx {
        fast_errors: true,
        ..ctx
    };
    if let Ok((rest, output)) = parser(fast) {
        return Ok((tokens.len() - rest.len(), output));
    }

    let error_tracker = ParseErrorTracker::new();
    match parser(ctx.with_error_tracker(&error_tracker)) {
        Ok((rest, output)) => {
            debug_assert!(
                false,
                "fast parse failed where the diagnostic parse succeeded"
            );
            Ok((tokens.len() - rest.len(), output))
        }
        Err(error) => Err(error_tracker.best_error(error)),
    }
}

impl<'a> ParseCtx<'a> {
    pub fn with_error_tracker(mut self, tracker: &'a ParseErrorTracker) -> Self {
        self.error_tracker = Some(tracker);
        self
    }

    /// A fresh context for parsing synthesized `tokens`, keeping this parse's
    /// error mode.
    pub fn nested<'b>(&self, tokens: &'b [Token]) -> ParseCtx<'b>
    where
        'a: 'b,
    {
        ParseCtx {
            fast_errors: self.fast_errors,
            ..ParseCtx::from(tokens, self.config)
        }
    }

    /// The error for an unexpected `got` token; `expected` describes what the
    /// parser wanted and is only built when diagnostics are being collected.
    #[inline]
    pub fn unexpected(&self, expected: impl FnOnce() -> String, got: &Token) -> ParseError {
        if self.fast_errors {
            ParseError::Backtrack
        } else {
            ParseError::UnexpectedToken(expected(), got.clone())
        }
    }

    pub fn track_error(&self, error: &ParseError) {
        if let Some(tracker) = self.error_tracker {
            tracker.track(error);
        }
    }

    pub fn eof_span(&self) -> Span {
        self.eof_location
            .map(|(path, position)| Span {
                file_path: path.clone(),
                start: position,
                end: position,
            })
            .expect("parser input must retain its EOF source location")
    }

    pub fn is_empty(&self) -> bool {
        self.tokens.is_empty()
    }

    pub fn len(&self) -> usize {
        self.tokens.len()
    }

    pub fn consume(&self) -> Result<(Self, &'a Token), ParseError> {
        if let Some((level, span)) = self.invalid_indent {
            return Err(ParseError::UnexpectedIndent(level, span.clone()));
        }

        if self.tokens.is_empty() {
            return Err(ParseError::UnexpectedEOF(self.eof_span()));
        }

        Ok((
            ParseCtx {
                tokens: &self.tokens[1..],
                previous_token_end: Some(self.tokens[0].span.end),
                ..*self
            },
            &self.tokens[0],
        ))
    }

    pub fn indent(&self) -> Result<Self, ParseError> {
        if let Some((level, span)) = self.invalid_indent {
            return Err(ParseError::UnexpectedIndent(level, span.clone()));
        }

        Ok(ParseCtx {
            indent_level: self.indent_level + self.indent_step,
            ..*self
        })
    }

    pub fn dedent(&self) -> Result<Self, ParseError> {
        if let Some((level, span)) = self.invalid_indent {
            return Err(ParseError::UnexpectedIndent(level, span.clone()));
        }

        Ok(ParseCtx {
            indent_level: self.indent_level - self.indent_step,
            ..*self
        })
    }

    pub fn with_indent<F, T>(self, f: F) -> IResult<'a, T>
    where
        F: FnOnce(Self) -> IResult<'a, T>,
    {
        let new_ctx = self.indent()?;
        let (new_ctx, res) = f(new_ctx)?;
        let new_ctx = new_ctx.dedent()?;

        Ok((new_ctx, res))
    }

    pub fn seek(&self) -> Result<&'a Token, ParseError> {
        if let Some((level, span)) = self.invalid_indent {
            return Err(ParseError::UnexpectedIndent(level, span.clone()));
        }

        if self.tokens.is_empty() {
            return Err(ParseError::UnexpectedEOF(self.eof_span()));
        }

        Ok(&self.tokens[0])
    }

    pub fn seek_nth(&self, n: usize) -> Result<&'a Token, ParseError> {
        if let Some((level, span)) = self.invalid_indent {
            return Err(ParseError::UnexpectedIndent(level, span.clone()));
        }

        if self.tokens.len() <= n {
            return Err(ParseError::UnexpectedEOF(self.eof_span()));
        }

        Ok(&self.tokens[n])
    }

    pub fn from(tokens: &'a [Token], config: &'a Config) -> ParseCtx<'a> {
        let (mut indent_step, invalid_indent) = Self::determine_indent_step(tokens, config);

        if indent_step == 0 {
            indent_step = 4;
        }

        ParseCtx {
            tokens,
            previous_token_end: None,
            eof_location: tokens
                .last()
                .map(|token| (&token.span.file_path, token.span.end)),
            indent_level: 0,
            indent_step,
            invalid_indent,
            config,
            error_tracker: None,
            fast_errors: false,
            expr_ctx: ExprContext::default(),
            type_arg_mode: LiteralTypeArgMode::Allow,
        }
    }

    fn determine_indent_step(
        tokens: &'a [Token],
        _config: &Config,
    ) -> (usize, Option<(u8, &'a Span)>) {
        let mut indent_step = 0;
        let mut invalid_indent = None;

        for token in tokens {
            if let TokenType::Indent(level) = token.token_type {
                if level > 0 {
                    if level % 2 != 0 {
                        invalid_indent = Some((level, &token.span));
                        break;
                    }

                    if indent_step == 0 {
                        indent_step = level as usize;
                    }
                }
            }
        }

        (indent_step, invalid_indent)
    }
}

impl Copy for ParseCtx<'_> {}
