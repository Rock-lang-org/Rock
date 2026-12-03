use crate::{
    lexer::TokenType,
    parser::{engine::*, Assignment, AssignmentLHS, ParseType, Pattern, Statement},
};

use super::{expression, expression_from, parse_type, pattern, seek, unary_expr};

fn return_statement(stream: Input) -> IResult<Statement> {
    let span = stream.seek()?.span.clone();
    preceded(keyword("return"), expression.opt())
        .map(move |value| Statement::Return(value, span.clone()))
        .process(stream)
}

pub fn statement(stream: Input) -> IResult<Statement> {
    let jump = return_statement
        .or(preceded(keyword("continue"), expression.opt()).map(Statement::Continue))
        .or(preceded(keyword("break"), expression.opt()).map(Statement::Break));
    let result = if stream.fast_errors {
        jump.or(assignment_or_expression).process(stream)
    } else {
        jump.or(assignment.map(Statement::Assignment))
            .or(expression.map(Statement::Expression))
            .process(stream)
    };
    result.map_err(|e| e.with_context("statement"))
}

/// `assignment.or(expression)` without parsing the leading unary expression
/// twice: probing for an expression assignee parses it, and an expression
/// statement continues from that parse. Only used with fast errors, since it
/// skips tracking the probe's failures.
fn assignment_or_expression(stream: Input) -> IResult<Statement> {
    let statement_assignment = |lhs, after_lhs| -> IResult<Statement> {
        let (stream, (_, rhs)) = (TokenType::Equal, expression).process(after_lhs)?;
        Ok((stream, Statement::Assignment(Assignment { lhs, rhs })))
    };

    match pattern_assignee(stream) {
        Ok((after_lhs, (pattern, type_annotation))) => {
            let lhs = AssignmentLHS::Pattern {
                pattern,
                type_annotation,
            };
            return statement_assignment(lhs, after_lhs)
                .or_else(|_| expression.map(Statement::Expression).process(stream));
        }
        // A hard error ends `assignment_lhs` without trying an expression assignee.
        Err(ParseError::HardError(..)) => {
            return expression.map(Statement::Expression).process(stream)
        }
        Err(_) => {}
    }

    let Ok((after_unary, unary)) = unary_expr(stream) else {
        return expression.map(Statement::Expression).process(stream);
    };
    if seek(TokenType::Equal).process(after_unary).is_ok() {
        return statement_assignment(AssignmentLHS::Expression(unary), after_unary)
            .or_else(|_| expression.map(Statement::Expression).process(stream));
    }
    expression_from(stream, Some((after_unary, unary)))
        .map(|(stream, expression)| (stream, Statement::Expression(expression)))
}

pub fn assignment(stream: Input) -> IResult<Assignment> {
    (assignment_lhs, TokenType::Equal, expression)
        .map(|(lhs, _, rhs)| Assignment { lhs, rhs })
        .process(stream)
        .map_err(|e| e.with_context("assignment"))
}

pub fn assignment_lhs(stream: Input) -> IResult<AssignmentLHS> {
    pattern_assignee
        .map(|(pattern, type_annotation)| AssignmentLHS::Pattern {
            pattern,
            type_annotation,
        })
        .or(followed(unary_expr, seek(TokenType::Equal)).map(AssignmentLHS::Expression))
        .process(stream)
}

fn pattern_assignee(stream: Input) -> IResult<(Pattern, Option<ParseType>)> {
    followed(
        (pattern, preceded(TokenType::Colon, parse_type).opt()),
        seek(TokenType::Equal),
    )
    .process(stream)
}
