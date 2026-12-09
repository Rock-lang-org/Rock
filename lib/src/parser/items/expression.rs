use crate::lexer::{Token, TokenType};
use crate::parser::{
    engine::*, Argument, Expression, Ident, IdentOrNumber, IdentOrType, Operand, Operator,
    PrimaryExpr, RangeExpr, SecondaryExpr, Tuple, UnaryExpr,
};

use super::{
    ampersand_token, block, double_ampersand_token, empty_lines, empty_lines_permissive,
    function_shorthand, get_span, ident, ident_path, indent, instance, int, lambda_decl,
    matching_close_paren_len, mut_prefix, native_operator, operator, operator_token, parenthesis,
    r#loop, r#match,
};
use super::{indent_token, literal, parse_if, parse_type};

pub fn expression(stream: Input) -> IResult<Expression> {
    expression_from(stream, None)
}

/// Parses an expression at `stream`. `leading` is the result of
/// `unary_expr(stream)` when the caller already parsed it, so it is not
/// parsed again; the result is the same as `expression(stream)`.
pub(super) fn expression_from<'a>(
    stream: Input<'a>,
    leading: Option<(Input<'a>, UnaryExpr)>,
) -> IResult<'a, Expression> {
    let original_indent = stream.indent_level;
    let (mut stream, mut expression) = range_expression(stream, leading)?;
    let mut after_dot = stream.indent_level != original_indent;

    while !stream.expr_ctx.arg_list.is_inside() {
        let spaced_dot = matches!(
            stream.tokens.first().map(|token| &token.token_type),
            Some(TokenType::SpacedDot)
        );
        let member = if spaced_dot {
            Some(preceded(TokenType::SpacedDot, ident_or_number).process(stream)?)
        } else {
            match (
                TokenType::Eol,
                empty_lines_permissive,
                indent_token,
                TokenType::Dot,
            )
                .process(stream)
            {
                Ok((_, (_, _, level, _)))
                    if level as usize == original_indent + stream.indent_step
                        && stream.expr_ctx.infix_continuation_indent != Some(level as usize) =>
                {
                    Some(dot(stream)?)
                }
                _ => None,
            }
        };
        if let Some((next_stream, member)) = member {
            let (next_stream, trailing) = many(secondary).process(next_stream)?;
            let mut secondaries = vec![SecondaryExpr::Dot(member)];
            secondaries.extend(trailing);
            expression = append_secondaries(expression, secondaries);
            stream = next_stream;
            after_dot = true;
        } else if after_dot {
            // A method continuation temporarily raises the indent for its arguments.
            // Resume infix parsing at the enclosing expression's indent.
            let mut continuation = stream;
            continuation.indent_level = original_indent;
            let Ok((next_stream, (op, rhs))) = multiline_operator_continuation(continuation) else {
                break;
            };
            expression = Expression::BinopExpr(group_expression(expression), op, Box::new(rhs));
            stream = next_stream;
            after_dot = false;
        } else {
            break;
        }
    }

    // Dot continuations temporarily set their own indentation for arguments
    // and callbacks; they must not change the enclosing statement's level.
    stream.indent_level = original_indent;
    Ok((stream, expression))
}

fn range_expression<'a>(
    stream: Input<'a>,
    leading: Option<(Input<'a>, UnaryExpr)>,
) -> IResult<'a, Expression> {
    if let Ok((stream, (span, inclusive))) = range_operator(stream) {
        let (stream, end) = expression_without_spaced_dot.opt().process(stream)?;
        if inclusive && end.is_none() {
            return Err(ParseError::HardError(
                "inclusive range must have an end expression".to_string(),
                span,
            ));
        }
        return Ok((
            stream,
            Expression::Range(RangeExpr {
                start: None,
                end: end.map(Box::new),
                inclusive,
                span,
            }),
        ));
    }

    let (stream, start) = match leading {
        Some((stream, unary)) => expression_after_unary(stream, unary)?,
        None => expression_without_spaced_dot(stream)?,
    };
    let Ok((stream, (span, inclusive))) = range_operator(stream) else {
        return Ok((stream, start));
    };
    let (stream, end) = expression_without_spaced_dot.opt().process(stream)?;
    if inclusive && end.is_none() {
        return Err(ParseError::HardError(
            "inclusive range must have an end expression".to_string(),
            span,
        ));
    }

    Ok((
        stream,
        Expression::Range(RangeExpr {
            start: Some(Box::new(start)),
            end: end.map(Box::new),
            inclusive,
            span,
        }),
    ))
}

fn range_operator(stream: Input) -> IResult<(crate::lexer::Span, bool)> {
    (get_span, TokenType::DoubleDotEqual)
        .map(|(span, _)| (span, true))
        .or((get_span, TokenType::DoubleDot).map(|(span, _)| (span, false)))
        .process(stream)
}

fn expression_without_spaced_dot(stream: Input) -> IResult<Expression> {
    let (stream, unary) = unary_expr(stream)?;
    expression_after_unary(stream, unary)
}

/// The rest of `expression_without_spaced_dot` once its leading unary
/// expression is parsed; `stream` is positioned after it.
fn expression_after_unary(stream: Input, unary: UnaryExpr) -> IResult<Expression> {
    let (stream, base) = parse_cast_suffix(stream, Expression::UnaryExpr(unary))?;
    let (stream, binop) = (
        operator,
        // Allow expression continuation on the same line
        infix_rhs
            // Or on the next line with indentation
            .or(preceded(
                TokenType::Eol,
                preceded(
                    empty_lines,
                    preceded(indent_token, expression_without_spaced_dot),
                ),
            )),
    )
        // Or operator at the beginning of the next line (indented by one level)
        .or(multiline_operator_continuation)
        .opt()
        .process(stream)
        .map_err(|e| e.with_context("expression"))?;

    let Some((op, rhs)) = binop else {
        return Ok((stream, base));
    };
    Ok((stream, binary_expression(base, op, rhs)))
}

fn binary_expression(base: Expression, op: Operator, rhs: Expression) -> Expression {
    let lhs = match base {
        Expression::UnaryExpr(unary) => unary,
        expression => group_expression(expression),
    };
    Expression::BinopExpr(lhs, op, Box::new(rhs))
}

fn group_expression(expression: Expression) -> UnaryExpr {
    UnaryExpr::PrimaryExpr(PrimaryExpr {
        operand: Operand::Expression(Box::new(expression)),
        secondaries: None,
        type_annotation: None,
    })
}

fn append_secondaries(expression: Expression, mut trailing: Vec<SecondaryExpr>) -> Expression {
    if let Expression::UnaryExpr(UnaryExpr::PrimaryExpr(mut primary)) = expression {
        primary
            .secondaries
            .get_or_insert_with(Vec::new)
            .append(&mut trailing);
        Expression::UnaryExpr(UnaryExpr::PrimaryExpr(primary))
    } else {
        Expression::UnaryExpr(UnaryExpr::PrimaryExpr(PrimaryExpr {
            operand: Operand::Expression(Box::new(expression)),
            secondaries: Some(trailing),
            type_annotation: None,
        }))
    }
}

fn parse_cast_suffix(stream: Input, base: Expression) -> IResult<Expression> {
    if let Ok((stream_after_as, _)) = keyword("as").process(stream) {
        let previous_mode = stream_after_as.type_arg_mode;
        let mut cast_stream = stream_after_as;
        cast_stream.type_arg_mode = LiteralTypeArgMode::Disallow;
        if let Ok((mut stream2, ty)) = parse_type(cast_stream) {
            stream2.type_arg_mode = previous_mode;
            return Ok((stream2, Expression::CastExpr(Box::new(base), ty)));
        }
    }
    Ok((stream, base))
}

/// Parse a multiline operator continuation: operator at the beginning of the next line,
/// indented by exactly one level relative to the current indent.
/// Unlike `indented()`, this does NOT increase the indent context, so repeated
/// continuations all happen at the same indent level:
/// ```ignore
/// 2 + 3 + 4
///     + 5 + 6
///     + 7
/// ```
/// This is also disallowed in single-line function bodies (no newline after `->`)
fn multiline_operator_continuation(stream: Input) -> IResult<(Operator, Expression)> {
    if stream.expr_ctx.disallow_multiline_operators {
        return Err(ParseError::Fail);
    }

    let expected_indent = stream.indent_level + stream.indent_step;

    // Match Eol
    let (stream, _) = TokenType::Eol.process(stream)?;
    // Match empty lines
    let (stream, _) = empty_lines.process(stream)?;
    // Match indent token and check it's at the expected level
    let indent_span = stream
        .seek()
        .map(|token| token.span.clone())
        .unwrap_or_else(|_| stream.eof_span());
    let (stream, level) = indent_token.process(stream)?;
    if (level as usize) != expected_indent {
        return Err(ParseError::UnexpectedIndent(level, indent_span));
    }
    // Parse operator and expression WITHOUT increasing indent context
    // This allows subsequent continuations at the same indent level
    // A stuck prefix operator starts the nested body, not an infix continuation.
    let (stream, op) = operator_token.or(ampersand_token).process(stream)?;
    let (stream, rhs) = infix_rhs(stream)?;
    Ok((stream, (op, rhs)))
}

fn infix_rhs(mut stream: Input) -> IResult<Expression> {
    let continuation_indent = stream.indent_level + stream.indent_step;
    let previous = stream
        .expr_ctx
        .infix_continuation_indent
        .replace(continuation_indent);
    let (mut stream, rhs) = expression_without_spaced_dot(stream)?;
    stream.expr_ctx.infix_continuation_indent = previous;
    Ok((stream, rhs))
}

/// Applies a prefix operator. The lexer reads a run of `*` as one
/// operator; as a prefix it is one dereference per `*` (`**r` is `*(*r)`).
fn prefix_operator(op: Operator, operand: UnaryExpr) -> UnaryExpr {
    if op.value.len() < 2 || !op.value.bytes().all(|byte| byte == b'*') {
        return UnaryExpr::UnaryExpr(op, Box::new(operand));
    }
    (0..op.value.len()).rev().fold(operand, |operand, index| {
        let start = op.span.start + index;
        let deref = Operator {
            value: "*".to_string(),
            span: crate::lexer::Span {
                start,
                end: start + 1,
                ..op.span.clone()
            },
        };
        UnaryExpr::UnaryExpr(deref, Box::new(operand))
    })
}

pub fn unary_expr(stream: Input) -> IResult<UnaryExpr> {
    // At the start of an operand, even a spaced operator can be prefix.
    // Recognize borrows first so that `&&` still builds two reference layers.
    (ampersand_token, mut_prefix.opt(), unary_expr)
        .map(|(mut op, mut_tok, unary)| {
            if mut_tok.is_some() {
                op.value = "&mut".to_string();
            }
            UnaryExpr::UnaryExpr(op, Box::new(unary))
        })
        .or((double_ampersand_token, mut_prefix.opt(), unary_expr).map(
            |((outer, mut inner), mut_tok, unary)| {
                if mut_tok.is_some() {
                    inner.value = "&mut".to_string();
                }
                UnaryExpr::UnaryExpr(
                    outer,
                    Box::new(UnaryExpr::UnaryExpr(inner, Box::new(unary))),
                )
            },
        ))
        .or((operator, unary_expr).map(|(op, unary)| prefix_operator(op, unary)))
        .or(primary_expr.map(UnaryExpr::PrimaryExpr))
        .process(stream)
        .map_err(|e| e.with_context("unary expression"))
}

pub fn primary_expr(stream: Input) -> IResult<PrimaryExpr> {
    let (stream, (operand, secondaries_vec, type_annotation)) = (
        operand,
        many(secondary),
        preceded(TokenType::Colon, parse_type).opt(),
    )
        .process(stream)
        .map_err(|e| e.with_context("primary expression"))?;

    // Reject `Type.method` syntax: Instance with no fields followed by a Dot secondary
    // means the user wrote `String.from` instead of `String::from`.
    if let Operand::Instance(ref inst) = operand {
        if inst.fields.is_empty() {
            if let Some(SecondaryExpr::Dot(IdentOrNumber::Ident(ref method_ident))) =
                secondaries_vec.first()
            {
                let type_name = inst
                    .name
                    .path
                    .last()
                    .map(|seg| match seg {
                        IdentOrType::Type(t) => t.type_name(),
                        IdentOrType::Ident(i) => i.name.clone(),
                    })
                    .unwrap_or_else(|| "Type".to_string());
                // A SCREAMING_CASE name may be a const, whose fields and
                // methods are read with a dot like any value's.
                if type_name
                    .rsplit("::")
                    .next()
                    .is_some_and(super::is_const_name)
                {
                    return Ok((
                        stream,
                        PrimaryExpr {
                            operand,
                            secondaries: Some(secondaries_vec),
                            type_annotation,
                        },
                    ));
                }
                return Err(ParseError::HardError(
                    format!(
                        "Use '{}::{}' instead of '{}.{}' for associated function calls",
                        type_name, method_ident.name, type_name, method_ident.name
                    ),
                    method_ident.span.clone(),
                ));
            }
        }
    }

    Ok((
        stream,
        PrimaryExpr {
            operand,
            secondaries: if secondaries_vec.is_empty() {
                None
            } else {
                Some(secondaries_vec)
            },
            type_annotation,
        },
    ))
}

pub fn operand(stream: Input) -> IResult<Operand> {
    if stream.fast_errors {
        operand_dispatch(stream)
    } else {
        operand_chain(stream)
    }
}

fn operand_chain(stream: Input) -> IResult<Operand> {
    super::macro_invoc_expr
        .map(Operand::MacroInvoc)
        .or(super::do_expression)
        .or(reset_inside_argument_list(parse_if)
            .map(Box::new)
            .map(Operand::If))
        .or(reset_inside_argument_list(r#loop)
            .map(Box::new)
            .map(Operand::Loop))
        .or(reset_inside_argument_list(r#match)
            .map(Box::new)
            .map(Operand::Match))
        .or((
            get_span,
            keyword("unsafe"),
            reset_inside_argument_list(block),
        )
            .map(|(span, _, block)| Operand::Unsafe(block, span)))
        .or(self_ident)
        .or(reset_inside_argument_list(instance).map(Operand::Instance))
        // A parenthesized list followed by an arrow is a lambda's tuple
        // parameter pattern: `(a, b) -> a + b`.
        .or(tuple
            .followed_by(not(TokenType::DoubleColon))
            .followed_by(not(TokenType::Arrow))
            .followed_by(not(TokenType::UnitArrow))
            .followed_by(not(TokenType::CurriedArrow))
            .map(Operand::Tuple))
        .or(function_shorthand.map(Operand::LambdaDecl))
        // Try lambda_decl before parenthesized expressions so nested parameter
        // patterns such as `(&value) -> ...` are not parsed as unary borrows.
        .or(lambda_decl.map(Operand::LambdaDecl))
        .or(parenthesis(reset_inside_argument_list(expression))
            .followed_by(not(TokenType::DoubleColon))
            .map(Box::new)
            .map(Operand::Expression))
        // TODO: disallow function calls after literal
        .or(reset_inside_argument_list(literal).map(Operand::Literal))
        // Try lambda_decl before ident_path so that "param ->" is parsed as a lambda, not as an ident
        .or(native_operator.map(Operand::NativeOperator))
        .or(preceded(not(operator), ident_path.map(Operand::Ident)))
        .process(stream)
        .map_err(|e| e.with_context("operand"))
}

pub fn multiline_tuple(stream: Input) -> IResult<Vec<Expression>> {
    // For multiline tuples inside parentheses, we don't use indented() because
    // the parentheses themselves provide the grouping. We just need to handle
    // newlines and optional indentation.
    preceded(
        TokenType::Eol,
        preceded(
            empty_lines,
            separated_trailing(
                preceded(indent_token, separated1(expression, TokenType::Coma)),
                (
                    TokenType::Coma.opt(),
                    TokenType::Eol.followed_by(empty_lines),
                ),
            ),
        )
        .map(|elements| elements.into_iter().flatten().collect::<Vec<_>>()),
    )
    .followed_by(indent_token)
    .process(stream)
}

pub fn monoline_tuple(stream: Input) -> IResult<Vec<Expression>> {
    separated1(expression, TokenType::Coma).process(stream)
}

pub fn tuple(stream: Input) -> IResult<Tuple> {
    let (stream, (open_span, elements)) = tuple_elements(stream)?;
    if elements.len() < 2 {
        Err(ParseError::UnexpectedToken(
            TokenType::OpenParen.discriminant().to_string(),
            Token {
                token_type: TokenType::OpenParen,
                span: open_span,
            },
        ))
    } else {
        Ok((stream, Tuple { elements }))
    }
}

fn tuple_elements(stream: Input) -> IResult<(crate::lexer::Span, Vec<Expression>)> {
    (
        get_span,
        parenthesis(reset_inside_argument_list(
            multiline_tuple.or(monoline_tuple),
        )),
    )
        .process(stream)
}

/// Whether the content of the parenthesis opening `stream` starts on the
/// same line, so a tuple parse of it went through `monoline_tuple`.
fn starts_monoline_group(stream: Input) -> bool {
    (TokenType::OpenParen, empty_lines.opt())
        .process(stream)
        .is_ok_and(|(content, _)| {
            !matches!(
                content.tokens.first().map(|token| &token.token_type),
                Some(TokenType::Eol)
            )
        })
}

/// `operand` for fast-error parsing: the same alternatives in the same
/// order, but alternatives that cannot start with the leading token are
/// skipped, and a one-element parenthesized group parsed by the tuple attempt
/// is reused for the parenthesized-expression alternative instead of being
/// parsed again (which compounded with nesting depth).
///
/// Only the success value and `HardError` short-circuiting matter here: the
/// chain's other errors get wrapped with context, so callers cannot tell them
/// apart, and a failed fast parse is re-run through the full chain.
fn operand_dispatch(stream: Input) -> IResult<Operand> {
    let Some(first) = stream.tokens.first() else {
        return operand_chain(stream);
    };
    let first = &first.token_type;
    let is_keyword =
        |names: &[&str]| matches!(first, TokenType::Keyword(k) if names.contains(&k.as_str()));

    macro_rules! attempt {
        ($result:expr) => {
            match $result {
                Ok(parsed) => return Ok(parsed),
                Err(error @ ParseError::HardError(..)) => return Err(error.with_context("operand")),
                Err(_) => {}
            }
        };
    }

    if matches!(first, TokenType::MacroInvoc(_)) {
        attempt!(super::macro_invoc_expr
            .map(Operand::MacroInvoc)
            .process(stream));
    }
    if is_keyword(&["do"]) {
        attempt!(super::do_expression(stream));
    }
    if is_keyword(&["if"]) {
        attempt!(reset_inside_argument_list(parse_if)
            .map(Box::new)
            .map(Operand::If)
            .process(stream));
    }
    if is_keyword(&["loop", "for", "while"]) {
        attempt!(reset_inside_argument_list(r#loop)
            .map(Box::new)
            .map(Operand::Loop)
            .process(stream));
    }
    if is_keyword(&["match"]) {
        attempt!(reset_inside_argument_list(r#match)
            .map(Box::new)
            .map(Operand::Match)
            .process(stream));
    }
    if is_keyword(&["unsafe"]) {
        attempt!(unsafe_block(stream));
    }
    if matches!(first, TokenType::Arobase) {
        attempt!(self_ident(stream));
    }
    attempt!(reset_inside_argument_list(instance)
        .map(Operand::Instance)
        .process(stream));

    let open_paren = matches!(first, TokenType::OpenParen);
    let mut single_group = None;
    if open_paren {
        match tuple_elements(stream) {
            Ok((after, (_, elements))) if elements.len() >= 2 => {
                attempt!(tuple_operand_after(after, Tuple { elements }));
            }
            Ok((after, (_, mut elements))) if starts_monoline_group(stream) => {
                single_group = elements.pop().map(|expression| (after, expression));
            }
            Err(error @ ParseError::HardError(..)) => return Err(error.with_context("operand")),
            _ => {}
        }
        attempt!(function_shorthand.map(Operand::LambdaDecl).process(stream));
    }
    attempt!(lambda_decl.map(Operand::LambdaDecl).process(stream));
    if open_paren {
        match single_group {
            Some((after, expression)) => attempt!(not(TokenType::DoubleColon)
                .process(after)
                .map(|(after, _)| (after, Operand::Expression(Box::new(expression))))),
            None => attempt!(parenthesized_operand(stream)),
        }
    }
    if is_keyword(&["true", "false"])
        || matches!(
            first,
            TokenType::Number(_)
                | TokenType::Float(_)
                | TokenType::OpenBracket
                | TokenType::String(_)
                | TokenType::Char(_)
        )
    {
        attempt!(reset_inside_argument_list(literal)
            .map(Operand::Literal)
            .process(stream));
    }
    if matches!(first, TokenType::NativeOperator(_)) {
        attempt!(native_operator.map(Operand::NativeOperator).process(stream));
    }
    attempt!(preceded(not(operator), ident_path.map(Operand::Ident)).process(stream));
    Err(ParseError::Backtrack)
}

fn unsafe_block(stream: Input) -> IResult<Operand> {
    (
        get_span,
        keyword("unsafe"),
        reset_inside_argument_list(block),
    )
        .map(|(span, _, block)| Operand::Unsafe(block, span))
        .process(stream)
}

/// A parsed tuple is an operand unless it is a path head or a lambda's
/// parameter pattern: `(a, b) -> a + b`.
fn tuple_operand_after(after: Input, tuple: Tuple) -> IResult<Operand> {
    let (after, _) = (
        not(TokenType::DoubleColon),
        not(TokenType::Arrow),
        not(TokenType::UnitArrow),
        not(TokenType::CurriedArrow),
    )
        .process(after)?;
    Ok((after, Operand::Tuple(tuple)))
}

fn parenthesized_operand(stream: Input) -> IResult<Operand> {
    parenthesis(reset_inside_argument_list(expression))
        .followed_by(not(TokenType::DoubleColon))
        .map(Box::new)
        .map(Operand::Expression)
        .process(stream)
}

pub fn self_ident(stream: Input) -> IResult<Operand> {
    preceded(TokenType::Arobase, ident.map(Operand::SelfIdent))
        .or((get_span, TokenType::Arobase).map(|(span, _)| {
            Operand::SelfIdent(Ident {
                name: "self".to_string(),
                span,
            })
        }))
        .process(stream)
}

pub fn secondary(stream: Input) -> IResult<SecondaryExpr> {
    if stream.expr_ctx.arg_list.is_inside() {
        // A propagation suffix closes the current ungrouped application. Leave
        // it for the caller before parsing any following operator or suffix.
        // Delimited expressions and nested bodies establish their own context.
        if matches!(
            stream.tokens.first().map(|token| &token.token_type),
            Some(TokenType::Interogation)
        ) {
            return Err(ParseError::ShortCircuit);
        }
        // Check for multiline dot
        if let Ok((_, (_, _, indent_level, _))) = (
            TokenType::Eol,
            empty_lines_permissive,
            indent_token,
            TokenType::Dot,
        )
            .process(stream)
        {
            // A new-line chain continues the completed inline call. Parentheses
            // or a separate multiline argument block can group an argument chain.
            if stream.expr_ctx.arg_list.is_inline() {
                return Err(ParseError::ShortCircuit);
            }

            // For multiline argument lists, calculate the method chain indent level
            // Arguments are at stream.indent_level, method chains would be at indent_level - indent_step
            let method_chain_level = if stream.indent_level >= stream.indent_step {
                stream.indent_level - stream.indent_step
            } else {
                0
            };

            // Only close if the dot is at or below the method chain level
            if (indent_level as usize) <= method_chain_level + stream.indent_step {
                return arguments_list_short_circuit(stream)
                    .and_then(|_| Err(ParseError::ShortCircuit));
            }
        }
    }

    let result = indice
        .map(SecondaryExpr::Indice)
        .or(dot.map(SecondaryExpr::Dot))
        .or(arguments.map(SecondaryExpr::Arguments))
        .or(TokenType::Interogation.map(|_| SecondaryExpr::Interogation))
        .process(stream)?;

    let (mut stream, secondary) = result;

    // Clear the multiline-dot flag after consuming a non-dot secondary.
    if !matches!(secondary, SecondaryExpr::Dot(_)) {
        stream.expr_ctx.after_multiline_dot = false;
    }

    Ok((stream, secondary))
}

pub fn arguments(stream: Input) -> IResult<Vec<Argument>> {
    stuck_op("!")
        .map(|_| vec![])
        .or(op("!").map(|_| vec![]))
        .or(tight_argument_before_dot)
        .or(preceded(
            not_inline_call_operator,
            inside_inline_argument_list(separated1(
                call_argument_expression.map(|arg| Argument { arg }),
                TokenType::Coma,
            )),
        ))
        .or(preceded(
            not(operator_token.or(ampersand_token)),
            preceded(
                not_multi_line_fn_call_short_circuit,
                preceded(
                    TokenType::Eol,
                    // Use context-aware argument parsing to avoid ambiguity
                    multiline_arguments_context_aware,
                ),
            ),
        ))
        .process(stream)
}

fn tight_argument_before_dot(stream: Input) -> IResult<Vec<Argument>> {
    // `f(x).field` projects from the call, while `f (x).field`
    // passes the projection as an argument.
    if !stream.tokens.first().is_some_and(|token| {
        token.token_type == TokenType::OpenParen
            && stream.previous_token_end == Some(token.span.start)
    }) {
        return Err(ParseError::Fail);
    }
    // A grouped operand ends at the matching `)`, so without a `.` after it
    // this fails; skip parsing the group twice (here and as the call's
    // argument), which compounded with nesting. The diagnostic parse keeps
    // the full attempt so its errors are still tracked.
    if stream.fast_errors {
        let close = 1 + matching_close_paren_len(&stream.tokens[1..]);
        if !matches!(
            stream.tokens.get(close + 1).map(|token| &token.token_type),
            Some(TokenType::Dot)
        ) {
            return Err(ParseError::Fail);
        }
    }
    let (stream, operand) = operand(stream)?;
    if !matches!(operand, Operand::Expression(_) | Operand::Tuple(_))
        || !matches!(
            stream.tokens.first().map(|token| &token.token_type),
            Some(TokenType::Dot)
        )
    {
        return Err(ParseError::Fail);
    }
    Ok((
        stream,
        vec![Argument {
            arg: Expression::UnaryExpr(UnaryExpr::PrimaryExpr(PrimaryExpr {
                operand,
                secondaries: None,
                type_annotation: None,
            })),
        }],
    ))
}

fn not_inline_call_operator(stream: Input) -> IResult<()> {
    let first_token = stream.tokens.first();
    let second_token = stream.tokens.get(1);
    let first = first_token.map(|token| &token.token_type);
    let second = second_token.map(|token| &token.token_type);
    if matches!(
        first,
        Some(TokenType::DoubleDot | TokenType::DoubleDotEqual)
    ) {
        return Err(ParseError::Fail);
    }
    let starts_ampersand = matches!(first, Some(TokenType::Ampersand));
    let starts_shared_reference = starts_ampersand
        && first_token
            .zip(second_token)
            .is_some_and(|(ampersand, operand)| ampersand.span.end == operand.span.start);
    let starts_mut_reference = starts_ampersand
        && (matches!(second, Some(TokenType::Keyword(keyword)) if keyword == "mut")
            || matches!(second, Some(TokenType::Caret)));

    if starts_shared_reference || starts_mut_reference {
        Ok((stream, ()))
    } else {
        not(operator_token.or(ampersand_token)).process(stream)
    }
}

fn call_argument_expression(stream: Input) -> IResult<Expression> {
    call_hole_expression.or(expression).process(stream)
}

fn call_hole_expression(stream: Input) -> IResult<Expression> {
    (
        get_span,
        TokenType::Underscore,
        not(TokenType::Arrow
            .or(TokenType::UnitArrow)
            .or(TokenType::CurriedArrow)),
    )
        .map(|(span, _, _)| {
            Expression::UnaryExpr(UnaryExpr::PrimaryExpr(PrimaryExpr {
                operand: Operand::CallHole(span),
                secondaries: None,
                type_annotation: None,
            }))
        })
        .process(stream)
}

// Wrapper parser that restores indent level after parsing an expression
// Used for multiline arguments to prevent nested multiline dots from affecting subsequent arguments
struct ExpressionWithIndentRestore {
    target_indent: usize,
}

impl Parser for ExpressionWithIndentRestore {
    type Output = Argument;

    fn process<'a>(&mut self, mut stream: Input<'a>) -> IResult<'a, Self::Output> {
        // Restore the indent level before checking indent
        // This ensures that nested multiline dots from the previous argument don't affect this one
        stream.indent_level = self.target_indent;

        let (stream, _) = indent.process(stream)?;
        // A spaced operator on a continuation line belongs to the enclosing
        // expression. Keep accepting `&&` as a double borrow.
        if matches!(
            stream.tokens.first().map(|token| &token.token_type),
            Some(TokenType::Operator(_) | TokenType::Caret)
        ) && double_ampersand_token(stream).is_err()
        {
            return Err(ParseError::Fail);
        }
        let (mut stream, expr) = call_hole_expression.or(expression).process(stream)?;

        // Restore again after parsing the expression
        stream.indent_level = self.target_indent;
        Ok((stream, Argument { arg: expr }))
    }
}

pub fn multiline_arguments_context_aware(stream: Input) -> IResult<Vec<Argument>> {
    // Smart argument parsing that prevents ambiguous syntax
    // Arguments must be indented MORE than the current context to avoid ambiguity

    // Check the actual indentation level of the arguments
    let (arg_indent_level, arg_indent_span) = if let Ok(token) = stream.seek() {
        if let TokenType::Indent(level) = token.token_type {
            (level as usize, token.span.clone())
        } else {
            (0, token.span.clone())
        }
    } else {
        return Err(ParseError::UnexpectedEOF(stream.eof_span()));
    };

    // Arguments must be indented MORE than the current context
    if arg_indent_level <= stream.indent_level {
        // Not indented at all - definitely not arguments
        return Err(ParseError::UnexpectedIndent(
            arg_indent_level as u8,
            arg_indent_span.clone(),
        ));
    }

    // Prevent ambiguous cases where arguments could be confused with method chains
    // This only applies at the base level (indent 0) where multiline dots create ambiguity
    // Inside function bodies or other nested contexts, there's no ambiguity
    if stream.indent_level == 0 && stream.expr_ctx.after_multiline_dot {
        if arg_indent_level == stream.indent_step {
            // At base level immediately after a multiline dot chain, one indent step is ambiguous:
            // it could start arguments or continue the surrounding call chain.
            return Err(ParseError::UnexpectedIndent(
                arg_indent_level as u8,
                arg_indent_span,
            ));
        }
    }

    // Parse arguments at their actual indent level (which we've already validated)
    // We need to temporarily set the stream's indent level to match the arguments
    let original_indent = stream.indent_level;
    let mut arg_stream = stream;
    arg_stream.indent_level = arg_indent_level;

    let result = inside_argument_list(separated1(
        ExpressionWithIndentRestore {
            target_indent: arg_indent_level,
        },
        TokenType::Eol,
    ))
    .process(arg_stream);

    // Restore the original indent level in the returned stream
    match result {
        Ok((mut stream, args)) => {
            stream.indent_level = original_indent;
            Ok((stream, args))
        }
        Err(e) => Err(e),
    }
}

pub fn inside_argument_list<P: Parser>(mut parser: P) -> impl FnMut(Input) -> IResult<P::Output> {
    move |mut stream| {
        let old_mode = stream.expr_ctx.arg_list;
        if old_mode == ArgumentListMode::None {
            stream.expr_ctx.arg_list = ArgumentListMode::Multiline;
        }

        let (mut stream, t) = parser.process(stream)?;
        stream.expr_ctx.arg_list = old_mode;
        Ok((stream, t))
    }
}

pub fn inside_inline_argument_list<P: Parser>(
    mut parser: P,
) -> impl FnMut(Input) -> IResult<P::Output> {
    move |mut stream| {
        let old_mode = stream.expr_ctx.arg_list;
        stream.expr_ctx.arg_list = ArgumentListMode::Inline;

        let (mut stream, t) = parser.process(stream)?;
        stream.expr_ctx.arg_list = old_mode;
        Ok((stream, t))
    }
}

pub fn reset_inside_argument_list<P: Parser>(
    mut parser: P,
) -> impl FnMut(Input) -> IResult<P::Output> {
    move |mut stream| {
        let old_mode = stream.expr_ctx.arg_list;
        stream.expr_ctx.arg_list = ArgumentListMode::None;

        let (mut stream, t) = parser.process(stream)?;
        stream.expr_ctx.arg_list = old_mode;
        Ok((stream, t))
    }
}

pub fn disallow_multiline_operators<P: Parser>(
    mut parser: P,
) -> impl FnMut(Input) -> IResult<P::Output> {
    move |mut stream| {
        let old_value = stream.expr_ctx.disallow_multiline_operators;
        stream.expr_ctx.disallow_multiline_operators = true;

        let (mut stream, t) = parser.process(stream)?;
        stream.expr_ctx.disallow_multiline_operators = old_value;
        Ok((stream, t))
    }
}

pub fn disallow_multiline_fn_call<P: Parser>(
    mut parser: P,
) -> impl FnMut(Input) -> IResult<P::Output> {
    move |mut stream| {
        let old_value = stream.expr_ctx.disallow_multiline_fn_call;
        stream.expr_ctx.disallow_multiline_fn_call = true;

        let (mut stream, t) = parser.process(stream)?;
        stream.expr_ctx.disallow_multiline_fn_call = old_value;
        Ok((stream, t))
    }
}

pub fn not_multi_line_fn_call_short_circuit(stream: Input) -> IResult<()> {
    if stream.expr_ctx.disallow_multiline_fn_call {
        Err(ParseError::ShortCircuit)
    } else {
        Ok((stream, ()))
    }
}

pub fn arguments_list_short_circuit(stream: Input) -> IResult<()> {
    // Don't modify the stream here - just return the error
    // The wrapper functions will handle restoring the flags
    if !stream.expr_ctx.arg_list.is_inside() {
        return Ok((stream, ()));
    }

    Err(ParseError::ShortCircuit)
}

pub fn dot(stream: Input) -> IResult<IdentOrNumber> {
    // For multiline dots, update the indent level to match the dot's indent
    // This is needed so that lambda arguments after the dot have the correct indent context
    // But don't do this inside argument lists, as it would break multiline argument parsing
    let result = (
        TokenType::Eol,
        empty_lines_permissive,
        indent_token,
        TokenType::Dot,
    )
        .process(stream);

    if let Ok((stream, (_, _, dot_indent_level, _))) = result {
        // If the dot's indent level is less than the current indent level,
        // it belongs to an outer scope and should not be consumed here
        // This prevents lambda bodies from consuming dots that belong to the outer expression
        // A same-line lambda body in an inline argument also leaves dots at
        // the enclosing chain's indent to that chain.
        if (dot_indent_level as usize) < stream.indent_level
            || stream.expr_ctx.infix_continuation_indent == Some(dot_indent_level as usize)
            || stream
                .expr_ctx
                .lambda_body_chain_indent
                .is_some_and(|chain_indent| dot_indent_level as usize <= chain_indent)
        {
            return Err(ParseError::Fail);
        }

        // Parse the identifier after the dot
        let (stream, ident) = ident_or_number.process(stream)?;

        // Update the indent level to match the dot's indent, but only if we're not inside an argument list
        // Inside argument lists, the indent level is managed by ExpressionWithIndentRestore
        let mut stream = stream;
        if !stream.expr_ctx.arg_list.is_inside() {
            stream.indent_level = dot_indent_level as usize;
        }
        stream.expr_ctx.after_multiline_dot = true;

        return Ok((stream, ident));
    }

    // Try inline dots
    let (mut stream, ident) = preceded(TokenType::Dot, ident_or_number).process(stream)?;
    stream.expr_ctx.after_multiline_dot = false;
    Ok((stream, ident))
}

pub fn ident_or_number(stream: Input) -> IResult<IdentOrNumber> {
    ident
        .map(IdentOrNumber::Ident)
        .or(int.map(IdentOrNumber::Number))
        .process(stream)
}

pub fn indice(stream: Input) -> IResult<Box<Expression>> {
    preceded(
        TokenType::OpenBracket,
        followed(
            reset_inside_argument_list(expression).map(Box::new),
            TokenType::CloseBracket,
        ),
    )
    .process(stream)
}
