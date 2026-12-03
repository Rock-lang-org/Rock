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

/// Parses `source` through `parse_tokens` (fast errors, leading-token
/// dispatch) and through the full diagnostic combinator chain, which must
/// agree on both the AST and the reported error. Returns whether it parsed.
fn assert_fast_parse_matches_diagnostic_parse(path: &str, source: &str) -> bool {
    use crate::lexer::Lexer;
    use crate::parser::{module_inline, parse_tokens, ParseCtx, ParseErrorTracker, Parser};

    let config = Config::default();
    let tokens = Lexer::new(PathBuf::from(path), source)
        .and_then(|mut lexer| lexer.collect())
        .unwrap_or_else(|error| panic!("{path} should lex: {error:?}"));

    let fast = parse_tokens(&tokens, &config, module_inline);
    let tracker = ParseErrorTracker::new();
    let diagnostic = module_inline
        .process(ParseCtx::from(&tokens, &config).with_error_tracker(&tracker))
        .map(|(rest, module)| (tokens.len() - rest.len(), module))
        .map_err(|error| tracker.best_error(error));

    match (fast, diagnostic) {
        (Ok(fast), Ok(diagnostic)) => {
            assert!(fast == diagnostic, "{path}: ASTs differ");
            true
        }
        (Err(fast), Err(diagnostic)) => {
            assert!(!matches!(fast, ParseError::Backtrack), "{path}: {fast:?}");
            assert_eq!(format!("{fast:?}"), format!("{diagnostic:?}"), "{path}");
            false
        }
        (fast, diagnostic) => panic!(
            "{path}: fast parse ok={} but diagnostic parse ok={}",
            fast.is_ok(),
            diagnostic.is_ok()
        ),
    }
}

#[test]
fn fast_parse_matches_diagnostic_parse_on_std() {
    fn visit(dir: &std::path::Path, files: &mut Vec<PathBuf>) {
        for entry in std::fs::read_dir(dir).expect("std source directory") {
            let path = entry.expect("std directory entry").path();
            if path.is_dir() {
                visit(&path, files);
            } else if path.extension().is_some_and(|ext| ext == "rk") {
                files.push(path);
            }
        }
    }

    let mut files = Vec::new();
    visit(
        &PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../std/src"),
        &mut files,
    );
    assert!(!files.is_empty(), "std sources should be found");
    for file in files {
        let source = std::fs::read_to_string(&file).expect("std source should be readable");
        let path = file.display().to_string();
        assert!(
            assert_fast_parse_matches_diagnostic_parse(&path, &source),
            "{path} should parse"
        );
    }
}

#[test]
fn fast_parse_matches_diagnostic_parse_on_grouping_and_statements() {
    let parses = [
        // Parenthesized groups, nested, as tuples, as call arguments and
        // projected from a tight call.
        "main = ->\n    a = ((1 + 2) * (3))\n    b = (a, (a, a))\n    f(g(h(a))).x\n    f (a).x\n    0\n",
        // Multiline tuple.
        "main = ->\n    t = (\n        1,\n        2\n    )\n    t\n",
        // Operator sections and lambdas with tuple parameters.
        "main = ->\n    xs.map (+ 1)\n    xs.map (.len)\n    xs.map ((a, b) -> a + b)\n    xs.map (&v) -> v\n    0\n",
        // Pattern and expression assignees, then expression statements that
        // start like an assignee.
        "main = ->\n    (a, b) = pair\n    x: I64 = 1\n    v.field = 2\n    v.field\n    a.b c, d\n    return a\n",
        // Keyword-led operands and literals.
        "main = ->\n    if a then b else c\n    for x in xs\n        x\n    unsafe\n        x\n    @field\n    [1, 2]\n    'c'\n    \"s\"\n    true\n",
    ];
    // One-element multiline group, unclosed group, stray close, missing
    // assignment value.
    let fails = [
        "main = ->\n    u = (\n        1\n    )\n    u\n",
        "main = ->\n    a = (1 +\n",
        "main = ->\n    f a)\n",
        "main = ->\n    a =\n",
    ];
    for (index, source) in parses.iter().enumerate() {
        let path = format!("parses{index}.rk");
        assert!(
            assert_fast_parse_matches_diagnostic_parse(&path, source),
            "{path} should parse"
        );
    }
    for (index, source) in fails.iter().enumerate() {
        let path = format!("fails{index}.rk");
        assert!(
            !assert_fast_parse_matches_diagnostic_parse(&path, source),
            "{path} should fail"
        );
    }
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
