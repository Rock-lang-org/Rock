use crate::ast::*;
use crate::parser::items::tests::common::lex_test;
use crate::parser::{expression, ParseCtx, Parser};
use crate::Config;

fn parse(source: &str) -> Expression {
    let tokens = lex_test(source);
    let config = Config::default();
    let (rest, parsed) = expression
        .process(ParseCtx::from(&tokens, &config))
        .unwrap();
    assert!(rest.is_empty(), "unparsed tokens in {source}: {rest:?}");
    parsed
}

fn primary(expression: &Expression) -> &PrimaryExpr {
    let Expression::UnaryExpr(UnaryExpr::PrimaryExpr(primary)) = expression else {
        panic!("expected a primary expression: {expression:?}");
    };
    primary
}

fn secondaries(expression: &Expression) -> &[SecondaryExpr] {
    primary(expression)
        .secondaries
        .as_deref()
        .unwrap_or_default()
}

fn parse_in_body(source: &str) -> Expression {
    let program = crate::parser::parse_string(
        &format!("main = ->\n    {}\n", source.replace('\n', "\n    ")),
        &Config::default(),
    )
    .unwrap();
    let TopLevel::FunctionDecl(function) = &program.module.top_levels[0] else {
        panic!("expected function");
    };
    let Statement::Expression(expression) = &function.lambda.body.statements[0] else {
        panic!("expected expression");
    };
    expression.clone()
}

#[test]
fn multiline_chain_follows_completed_inline_call() {
    for source in [
        "make \"path\"\n    .unwrap_or -1\n    .println!",
        "make arg\n    .unwrap_or 0\n    .println!",
        "make first, second\n    .unwrap_or 0\n    .println!",
        "make nested arg\n    .unwrap_or 0\n    .println!",
        "make &mut arg\n    .unwrap_or 0\n    .println!",
        "make arg\n\n    // Continue the call.\n    .unwrap_or 0\n    .println!",
    ] {
        let parsed = parse_in_body(source);
        assert!(
            matches!(
                secondaries(&parsed),
                [
                    SecondaryExpr::Arguments(_),
                    SecondaryExpr::Dot(_),
                    SecondaryExpr::Arguments(_),
                    SecondaryExpr::Dot(_),
                    SecondaryExpr::Arguments(_)
                ]
            ),
            "{source}: {parsed:?}"
        );
    }
}

#[test]
fn multiline_chain_can_explicitly_belong_to_an_argument() {
    let parsed = parse("consume (make arg\n    .finish!)");
    let [SecondaryExpr::Arguments(arguments)] = secondaries(&parsed) else {
        panic!("expected a single outer call: {parsed:?}");
    };
    let Operand::Expression(inner) = &primary(&arguments[0].arg).operand else {
        panic!("expected an explicitly grouped argument");
    };
    assert!(matches!(
        secondaries(inner),
        [
            SecondaryExpr::Arguments(_),
            SecondaryExpr::Dot(_),
            SecondaryExpr::Arguments(_)
        ]
    ));
}

#[test]
fn multiline_chain_restores_statement_indentation() {
    let source = "main = !->\n    make 1\n        .unwrap_or 0\n        .println!\n    make 2\n        .unwrap_or 0\n        .println!\n";
    let program = crate::parser::parse_string(source, &Config::default()).unwrap();
    let TopLevel::FunctionDecl(function) = &program.module.top_levels[0] else {
        panic!("expected function");
    };
    assert_eq!(function.lambda.body.statements.len(), 2);
}

#[test]
fn call_result_propagation_precedes_any_following_infix_operator() {
    for operator in ["|>", "|>>", "+", "*", "==", "&&", "<+>"] {
        let source = format!("make &mut value? {operator} other");
        let parsed = parse(&source);
        let Expression::BinopExpr(UnaryExpr::PrimaryExpr(call), actual, _) = &parsed else {
            panic!("expected the operator outside the propagated call: {source}: {parsed:?}");
        };
        assert_eq!(actual.value, operator);
        assert!(matches!(
            call.secondaries.as_deref(),
            Some([SecondaryExpr::Arguments(_), SecondaryExpr::Interogation])
        ));
    }
}

#[test]
fn call_result_propagation_precedes_suffixes_and_reapplication() {
    for source in [
        "make value?.next 1?",
        "make value?[0]",
        "make value??",
        "make value? argument?",
    ] {
        let parsed = parse(source);
        assert!(
            matches!(
                secondaries(&parsed),
                [SecondaryExpr::Arguments(_), SecondaryExpr::Interogation, ..]
            ),
            "{source}: {parsed:?}"
        );
    }
    let parsed = parse("make value? as I32");
    let Expression::CastExpr(inner, _) = parsed else {
        panic!("expected a cast");
    };
    assert!(matches!(
        secondaries(&inner),
        [SecondaryExpr::Arguments(_), SecondaryExpr::Interogation]
    ));
}

#[test]
fn call_result_propagation_completes_expression_arguments_and_nested_calls() {
    for source in [
        "make a + b?",
        "make nested value?",
        "make first, nested second?",
    ] {
        let parsed = parse(source);
        assert!(
            matches!(
                secondaries(&parsed),
                [SecondaryExpr::Arguments(_), SecondaryExpr::Interogation]
            ),
            "{source}: {parsed:?}"
        );
    }
}

#[test]
fn argument_delimiters_keep_inner_propagation_local() {
    for source in [
        "consume (value?)",
        "consume dummy, [value?]",
        "consume dummy, [value?; 2]",
        "consume values[index?]",
        "consume (left?, right?)",
        "consume if flag then left? else right?",
        "consume Box value: item?",
        "consume (value -> make value?)",
    ] {
        let parsed = parse(source);
        assert!(
            matches!(secondaries(&parsed), [SecondaryExpr::Arguments(_)]),
            "{source}: {parsed:?}"
        );
    }
    let parsed = parse("consume (left?), right?");
    assert!(matches!(
        secondaries(&parsed),
        [SecondaryExpr::Arguments(_), SecondaryExpr::Interogation]
    ));
}

#[test]
fn ungrouped_propagation_ends_the_call_before_a_comma() {
    assert!(
        crate::parser::parse_string("main = -> consume left?, right\n", &Config::default(),)
            .is_err()
    );
}

fn lambda_argument(secondary: &SecondaryExpr) -> &LambdaDecl {
    let SecondaryExpr::Arguments(arguments) = secondary else {
        panic!("expected call arguments: {secondary:?}");
    };
    let Operand::LambdaDecl(lambda) = &primary(&arguments[0].arg).operand else {
        panic!("expected a lambda argument: {arguments:?}");
    };
    lambda
}

fn lambda_body(lambda: &LambdaDecl) -> &Expression {
    let [Statement::Expression(body)] = lambda.body.statements.as_slice() else {
        panic!("expected a single expression body: {lambda:?}");
    };
    body
}

#[test]
fn same_line_lambda_body_ends_before_the_next_chain_link() {
    let parsed = parse_in_body(
        "read_line!\n    .map_err _ -> \"Could not read input.\"\n    .and_then parse_guess\n    .map (.cmp &secret)\n    .and_then check_order\n    .map (win next)\n    .map_err (retry secret, next)",
    );
    let links = secondaries(&parsed);
    assert_eq!(links.len(), 13, "{parsed:?}");
    assert!(links
        .iter()
        .skip(1)
        .step_by(2)
        .all(|link| matches!(link, SecondaryExpr::Dot(_))));
    let body = lambda_body(lambda_argument(&links[2]));
    assert!(
        matches!(primary(body).operand, Operand::Literal(_)) && secondaries(body).is_empty(),
        "{body:?}"
    );

    for source in [
        "values\n    .map value -> value.amount\n    .filter keep",
        "values\n    .map value -> scale value, 2\n    .filter keep",
        "values\n    .map value -> scale value\n\n    // Keep the chain going.\n    .filter keep",
        "values\n    .map value -> other -> value\n    .filter keep",
        "values\n    .each value !-> value.println!\n    .filter keep",
    ] {
        let parsed = parse_in_body(source);
        let links = secondaries(&parsed);
        assert!(
            matches!(
                links,
                [
                    SecondaryExpr::Dot(_),
                    SecondaryExpr::Arguments(_),
                    SecondaryExpr::Dot(_),
                    SecondaryExpr::Arguments(_)
                ]
            ),
            "{source}: {parsed:?}"
        );
        lambda_argument(&links[1]);
    }
}

#[test]
fn multiline_lambda_bodies_keep_their_deeper_continuations() {
    // A deeper dot continues the same-line body; the next link at the chain's
    // indentation still belongs to the enclosing chain.
    let parsed =
        parse_in_body("values\n    .map value -> value\n        .amount\n    .filter keep");
    let links = secondaries(&parsed);
    assert_eq!(links.len(), 4, "{parsed:?}");
    let body = lambda_body(lambda_argument(&links[1]));
    assert!(
        matches!(secondaries(body), [SecondaryExpr::Dot(_)]),
        "{body:?}"
    );

    // An indented block body keeps its own multiline chain.
    let parsed = parse_in_body(
        "values\n    .map value ->\n        value\n            .amount\n            .round!\n    .filter keep",
    );
    let links = secondaries(&parsed);
    assert_eq!(links.len(), 4, "{parsed:?}");
    let body = lambda_body(lambda_argument(&links[1]));
    assert!(
        matches!(
            secondaries(body),
            [
                SecondaryExpr::Dot(_),
                SecondaryExpr::Dot(_),
                SecondaryExpr::Arguments(_)
            ]
        ),
        "{body:?}"
    );

    // Outside a chain, an indented dot after a same-line body still extends it.
    let parsed = parse_in_body("consume value -> value\n    .amount");
    let links = secondaries(&parsed);
    assert!(matches!(links, [SecondaryExpr::Arguments(_)]), "{parsed:?}");
    let body = lambda_body(lambda_argument(&links[0]));
    assert!(
        matches!(secondaries(body), [SecondaryExpr::Dot(_)]),
        "{body:?}"
    );
}
