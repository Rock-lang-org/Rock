use std::path::PathBuf;

use crate::ast::TopLevel;
use crate::parser::{parse_source, parse_string, ParseError};
use crate::Config;

#[test]
fn parse_source_sets_module_filepath_without_reading_sibling_modules() {
    let path = PathBuf::from("/virtual/app/main.rk");
    let module = parse_source(
        path.clone(),
        "mod missing\nmain = -> 0\n",
        &Config::default(),
    )
    .expect("source text should parse without filesystem module lookup");

    assert_eq!(module.filepath, Some(path));
    match &module.top_levels[0] {
        TopLevel::Mod(ident, false) => assert_eq!(ident.name, "missing"),
        other => panic!("expected source-backed module declaration, got {other:?}"),
    }
}

#[test]
fn parse_string_remains_parser_only_and_has_no_filepath() {
    let program =
        parse_string("main = -> 0\n", &Config::default()).expect("inline source should parse");

    assert_eq!(program.module.filepath, None);
}

#[test]
fn parse_string_reports_oversized_integer_literal() {
    let result = parse_string("main = -> 184467440737095516160\n", &Config::default());

    assert!(result.is_err());
}

#[test]
fn parse_string_reports_odd_indentation() {
    let result = parse_string("main = ->\n x\n", &Config::default());

    assert!(result.is_err());
}

#[test]
fn parse_string_reports_odd_indentation_at_the_indent_token() {
    let input = "main = ->\n x\n";
    let error = parse_string(input, &Config::default()).expect_err("odd indent should fail");

    let ParseError::UnexpectedIndent(level, span) = error else {
        panic!("expected an indentation error");
    };
    assert_eq!(level, 1);
    assert_eq!(span.file_path, PathBuf::from("<memory>"));
    assert_eq!(span.start, 10);
    assert_eq!(span.end, 11);
}

#[test]
fn parse_string_accepts_whitespace_only_blank_line() {
    let result = parse_string("main = ->\n    0\n \nfoo = -> 1\n", &Config::default());

    assert!(result.is_ok(), "parse failed: {result:?}");
}

#[test]
fn parse_string_rejects_odd_multiline_call_indent() {
    let result = parse_string("main = -> foo\n x\n", &Config::default());

    assert!(result.is_err());
}

#[test]
fn reentrant_parses_do_not_interfere_with_error_tracking() {
    use crate::lexer::{Lexer, Span, TokenType};
    use crate::parser::{IResult, ParseCtx, ParseErrorTracker, Parser};

    fn error_span(err: &ParseError) -> Option<&Span> {
        match err {
            ParseError::UnexpectedToken(_, token) => Some(&token.span),
            ParseError::UnexpectedEOF(span)
            | ParseError::UnexpectedIndent(_, span)
            | ParseError::ExpectedOneOrMore(span)
            | ParseError::HardError(_, span) => Some(span),
            ParseError::WithContext { error, .. } => error_span(error),
            _ => None,
        }
    }

    fn inner_reentrant<'a>(stream: ParseCtx<'a>) -> IResult<'a, ()> {
        let inner_err = parse_string("x = (\n", stream.config)
            .expect_err("inner re-entrant parse should fail with its own error");
        assert_eq!(
            error_span(&inner_err).map(|s| s.file_path.as_path()),
            Some(std::path::Path::new("<memory>")),
            "inner error must not be polluted by outer tracker: {inner_err:?}"
        );
        Err(ParseError::UnexpectedToken(
            "fallback".to_string(),
            stream.seek()?.clone(),
        ))
    }

    let config = Config::default();
    let outer_source = "alpha beta gamma delta\n";
    let outer_tokens = Lexer::new(PathBuf::from("outer.rk"), outer_source)
        .unwrap()
        .collect()
        .unwrap();

    let outer_tracker = ParseErrorTracker::new();
    let outer_ctx = ParseCtx::from(&outer_tokens, &config).with_error_tracker(&outer_tracker);

    // Outer combinator fails deeply on `outer.rk`, then invokes a re-entrant `parse_string`
    // on a completely separate failing source inside the fallback branch.
    let deep_outer_fail = (
        TokenType::Indent(0),
        TokenType::Ident("alpha".to_string()),
        TokenType::Ident("beta".to_string()),
        TokenType::Ident("gamma".to_string()),
        TokenType::Equal,
    )
        .map(|_| ());

    let err = deep_outer_fail
        .or(inner_reentrant)
        .process(outer_ctx)
        .expect_err("outer combinator should fail");
    let best_outer = outer_tracker.best_error(err);
    assert_eq!(
        error_span(&best_outer).map(|s| s.file_path.as_path()),
        Some(std::path::Path::new("outer.rk")),
        "outer tracker must retain outer.rk error after re-entrant inner parse: {best_outer:?}"
    );
    assert!(
        error_span(&best_outer).unwrap().start >= outer_source.find("delta").unwrap(),
        "outer tracker should keep the deep failure at 'delta', got {best_outer:?}"
    );
}
