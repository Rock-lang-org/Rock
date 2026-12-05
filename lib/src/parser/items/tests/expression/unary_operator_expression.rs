use crate::ast::*;
use crate::parser::items::tests::common::lex_test;
use crate::parser::items::*;
use crate::parser::*;
use crate::Config;

#[test]
fn unary_operator_expression() {
    let input = "-x";
    let tokens = lex_test(input);
    let config = Config::default();

    let (rest, expression) = expression
        .process(ParseCtx::from(&tokens, &config))
        .unwrap();

    match expression {
        Expression::UnaryExpr(UnaryExpr::UnaryExpr(op, _)) => {
            assert_eq!(op.value, "-");
        }
        _ => panic!("Expected unary expression, got: {:?}", expression),
    }
    assert_eq!(rest.len(), 0);
}

#[test]
fn unary_operator_mut_reference_expression() {
    let config = Config::default();

    let tokens = lex_test("&mut x");
    let (rest, parsed) = expression
        .process(ParseCtx::from(&tokens, &config))
        .unwrap();

    match parsed {
        Expression::UnaryExpr(UnaryExpr::UnaryExpr(op, _)) => {
            assert_eq!(op.value, "&mut");
        }
        _ => panic!("Expected mutable reference expression, got: {:?}", parsed),
    }
    assert_eq!(rest.len(), 0);

    let tokens = lex_test("&^ x");
    let (rest, parsed) = expression
        .process(ParseCtx::from(&tokens, &config))
        .unwrap();

    match parsed {
        Expression::UnaryExpr(UnaryExpr::UnaryExpr(op, _)) => {
            assert_eq!(op.value, "&mut");
        }
        _ => panic!("Expected mutable reference expression, got: {:?}", parsed),
    }
    assert_eq!(rest.len(), 0);

    let tokens = lex_test("&x");
    let (rest, parsed) = expression
        .process(ParseCtx::from(&tokens, &config))
        .unwrap();

    match parsed {
        Expression::UnaryExpr(UnaryExpr::UnaryExpr(op, _)) => {
            assert_eq!(op.value, "&");
        }
        _ => panic!("Expected shared reference expression, got: {:?}", parsed),
    }
    assert_eq!(rest.len(), 0);
}

fn prefix_operators(parsed: &UnaryExpr) -> Vec<(String, usize, usize)> {
    match parsed {
        UnaryExpr::UnaryExpr(op, operand) => {
            let mut ops = vec![(op.value.clone(), op.span.start, op.span.end)];
            ops.extend(prefix_operators(operand));
            ops
        }
        UnaryExpr::PrimaryExpr(_) => Vec::new(),
    }
}

#[test]
fn unary_double_ampersand_and_double_star_split_into_single_operators() {
    let config = Config::default();
    for (input, expected) in [
        ("&&x", vec![("&", 0, 1), ("&", 1, 2)]),
        ("&&mut x", vec![("&", 0, 1), ("&mut", 1, 2)]),
        ("**x", vec![("*", 0, 1), ("*", 1, 2)]),
        ("***x", vec![("*", 0, 1), ("*", 1, 2), ("*", 2, 3)]),
        ("*********x", (0..9).map(|at| ("*", at, at + 1)).collect()),
        ("&&&&&&&&&x", (0..9).map(|at| ("&", at, at + 1)).collect()),
        (
            "&&&&&mut x",
            vec![
                ("&", 0, 1),
                ("&", 1, 2),
                ("&", 2, 3),
                ("&", 3, 4),
                ("&mut", 4, 5),
            ],
        ),
    ] {
        let tokens = lex_test(input);
        let (rest, parsed) = expression
            .process(ParseCtx::from(&tokens, &config))
            .unwrap();
        let Expression::UnaryExpr(unary) = parsed else {
            panic!("{input}: expected a unary expression, got {parsed:?}");
        };
        let expected = expected
            .into_iter()
            .map(|(op, start, end)| (op.to_string(), start, end))
            .collect::<Vec<_>>();

        assert_eq!(prefix_operators(&unary), expected, "{input}");
        assert_eq!(rest.len(), 0, "{input}");
    }
}

#[test]
fn spaced_double_ampersand_stays_logical_and() {
    let config = Config::default();
    let tokens = lex_test("a && b");
    let (rest, parsed) = expression
        .process(ParseCtx::from(&tokens, &config))
        .unwrap();

    assert!(
        matches!(parsed, Expression::BinopExpr(_, ref op, _) if op.value == "&&"),
        "{parsed:?}"
    );
    assert_eq!(rest.len(), 0);
}
