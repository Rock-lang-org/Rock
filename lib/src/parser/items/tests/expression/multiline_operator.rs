use crate::ast::*;
use crate::lexer::Span;
use crate::parser::items::tests::common::assert_formatted_eq;
use crate::parser::items::tests::common::lex_test;
use crate::parser::items::*;
use crate::parser::*;
use crate::Config;

#[test]
fn multiline_operator() {
    // Test multiline operators with indentation on the RHS
    // This tests the "expression on next line with indentation" continuation
    let input = r#"foo +
    2"#;
    let tokens = lex_test(input);
    let config = Config::default();

    let (rest, expression) = expression
        .process(ParseCtx::from(&tokens, &config))
        .unwrap();

    assert_formatted_eq(
        &expression,
        &Expression::BinopExpr(
            UnaryExpr::PrimaryExpr(PrimaryExpr {
                operand: Operand::Ident(IdentifierPath {
                    path: vec![IdentOrType::Ident(Ident {
                        name: "foo".to_string(),
                        span: Span::test(),
                    })],
                }),
                secondaries: None,
                type_annotation: None,
            }),
            Operator {
                value: "+".to_string(),
                span: Span::test(),
            },
            Box::new(Expression::UnaryExpr(UnaryExpr::PrimaryExpr(PrimaryExpr {
                operand: Operand::Literal(Literal {
                    kind: crate::ast::LiteralKind::Number(2),
                    span: Span::test(),
                }),
                secondaries: None,
                type_annotation: None,
            }))),
        ),
    );
    assert_eq!(rest.len(), 0);
}

#[test]
fn multiline_operator_indented() {
    // Test operators at the beginning of an indented line
    let input = r#"foo
    + 2"#;
    let tokens = lex_test(input);
    let config = Config::default();

    let (rest, expression) = expression
        .process(ParseCtx::from(&tokens, &config))
        .unwrap();

    assert_formatted_eq(
        &expression,
        &Expression::BinopExpr(
            UnaryExpr::PrimaryExpr(PrimaryExpr {
                operand: Operand::Ident(IdentifierPath {
                    path: vec![IdentOrType::Ident(Ident {
                        name: "foo".to_string(),
                        span: Span::test(),
                    })],
                }),
                secondaries: None,
                type_annotation: None,
            }),
            Operator {
                value: "+".to_string(),
                span: Span::test(),
            },
            Box::new(Expression::UnaryExpr(UnaryExpr::PrimaryExpr(PrimaryExpr {
                operand: Operand::Literal(Literal {
                    kind: crate::ast::LiteralKind::Number(2),
                    span: Span::test(),
                }),
                secondaries: None,
                type_annotation: None,
            }))),
        ),
    );
    assert_eq!(rest.len(), 0);
}

#[test]
fn multiline_pipeline_is_not_a_call_with_prefix_operators() {
    let tokens = lex_test("number\n    |> transform\n    |> print");
    let config = Config::default();
    let (rest, expr) = expression
        .process(ParseCtx::from(&tokens, &config))
        .unwrap();

    assert_eq!(rest.len(), 0);
    let Expression::BinopExpr(_, op, _) = expr else {
        panic!("expected an infix pipeline, got {expr:?}");
    };
    assert_eq!(op.value, "|>");
}

#[test]
fn multiline_operator_chained() {
    // Test multiple operator continuations at the same indent level
    // All continuation lines should be at indent_level + indent_step
    let input = r#"2 + 3 + 4
    + 5 + 6
    + 7"#;
    let tokens = lex_test(input);
    let config = Config::default();

    let (rest, expr) = expression
        .process(ParseCtx::from(&tokens, &config))
        .unwrap();

    assert_eq!(rest.len(), 0);

    let mut next = &expr;
    for _ in 0..5 {
        let Expression::BinopExpr(_, op, rhs) = next else {
            panic!("expected a chain of five additions, got {expr:?}");
        };
        assert_eq!(op.value, "+");
        next = rhs;
    }
    assert!(matches!(next, Expression::UnaryExpr(_)));
}

#[test]
fn multiline_operator_not_allowed_without_indent() {
    // Operators on the next line WITHOUT indentation should NOT be consumed
    // This prevents confusion with export syntax like "< foo"
    let input = r#"foo
+ 2"#;
    let tokens = lex_test(input);
    let config = Config::default();

    let (rest, expr) = expression
        .process(ParseCtx::from(&tokens, &config))
        .unwrap();

    // Should only parse "foo", not consuming "+ 2"
    match &expr {
        Expression::UnaryExpr(_) => {}
        _ => panic!("Expected UnaryExpr (just 'foo'), got {:?}", expr),
    }
    // rest should contain Eol, Indent(0), +, 2
    assert!(rest.len() > 0);
}
