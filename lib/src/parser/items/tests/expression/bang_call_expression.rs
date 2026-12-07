use crate::ast::*;
use crate::lexer::Span;
use crate::parser::items::tests::common::lex_test;
use crate::parser::items::*;
use crate::parser::*;
use crate::Config;
use std::path::PathBuf;

#[test]
fn bang_call_expression() {
    let input = "hello!";
    let tokens = lex_test(input);
    let config = Config::default();

    let (rest, expression) = expression
        .process(ParseCtx::from(&tokens, &config))
        .unwrap();

    assert_eq!(
        expression,
        Expression::UnaryExpr(UnaryExpr::PrimaryExpr(PrimaryExpr {
            operand: Operand::Ident(IdentifierPath {
                path: vec![IdentOrType::Ident(Ident {
                    name: "hello".to_string(),
                    span: Span {
                        start: 0,
                        end: 5,
                        file_path: PathBuf::default().into(),
                    },
                })],
            }),
            secondaries: Some(vec![SecondaryExpr::Arguments(vec![])]),
            type_annotation: None,
        })),
    );

    assert_eq!(rest.len(), 0);
}

#[test]
fn bang_calls_chain_on_their_results() {
    let config = Config::default();
    for (input, calls) in [("make!!", 2), ("make!!!", 3), ("(make!)!", 1)] {
        let tokens = lex_test(input);
        let (rest, expression) = expression
            .process(ParseCtx::from(&tokens, &config))
            .unwrap();
        assert_eq!(rest.len(), 0, "{input}");
        let Expression::UnaryExpr(UnaryExpr::PrimaryExpr(primary)) = expression else {
            panic!("{input}: expected a primary expression");
        };
        let secondaries = primary.secondaries.unwrap_or_default();
        assert_eq!(secondaries.len(), calls, "{input}: {secondaries:?}");
        assert!(secondaries.iter().all(
            |secondary| matches!(secondary, SecondaryExpr::Arguments(args) if args.is_empty())
        ));
    }
}
