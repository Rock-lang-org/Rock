use crate::{
    ast::{
        GenericParamDecl, ParseArrayLen, ParseType, ParseTypeInner, TypeApplication, TypeHole,
        TypeLambda,
    },
    lexer::{Span, TokenType},
    parser::engine::*,
};

use super::{double_ampersand_token, get_span, mut_prefix, primitives};

pub fn parse_type(stream: Input) -> IResult<ParseType> {
    let (stream, mut ty) = if matches!(peek_token(&stream), Some(TokenType::TypeLambda)) {
        parse_type_lambda(stream)?
    } else {
        parse_type_application(stream)?
    };

    if matches!(peek_token(&stream), Some(TokenType::Arrow)) {
        let (stream, _) = TokenType::Arrow.process(stream)?;
        let rhs_is_grouped_return = if matches!(peek_token(&stream), Some(TokenType::OpenParen)) {
            parse_parenthesized_type(stream)
                .map(|(after_group, _)| !matches!(peek_token(&after_group), Some(TokenType::Arrow)))
                .unwrap_or(false)
        } else {
            false
        };
        let (stream, rhs) = parse_type_after_arrow(stream)?;
        let mut types = vec![ty];
        match rhs {
            rhs if rhs_is_grouped_return => types.push(rhs),
            ParseType::Function(mut rhs) => types.append(&mut rhs),
            rhs => types.push(rhs),
        }
        ty = ParseType::Function(types);
        Ok((stream, ty))
    } else {
        Ok((stream, ty))
    }
}

fn parse_type_after_arrow(stream: Input) -> IResult<ParseType> {
    let token = stream.seek()?;
    if matches!(
        &token.token_type,
        TokenType::Eof | TokenType::Eol | TokenType::CloseParen | TokenType::Coma
    ) {
        return Err(ParseError::UnexpectedToken(
            "type expression after '->'".to_string(),
            token.clone(),
        ));
    }
    parse_type(stream)
}

fn parse_type_application(stream: Input) -> IResult<ParseType> {
    let initial_mode = stream.type_arg_mode;
    let (mut stream, constructor) = parse_type_atom(stream)?;
    let mut args = Vec::new();
    let constructor_span = type_span(&constructor);
    let mut end_span = constructor_span.clone();

    loop {
        if !starts_type_atom(&stream) {
            break;
        }

        let (mut next_stream, arg) = parse_type_atom(stream)?;
        // A literal allowed after a comma does not lift the restriction for what follows.
        next_stream.type_arg_mode = initial_mode;
        end_span = type_span(&arg);
        args.push(arg);
        stream = next_stream;

        // Commas separate sibling arguments only after the constructor has
        // received an argument. This leaves `(A, B)` available to tuple parsing.
        if matches!(peek_token(&stream), Some(TokenType::Coma)) {
            let (mut after_comma, _) = TokenType::Coma.process(stream)?;
            // Where numbers are normally expression arguments, one after a comma can only be a
            // literal type argument: `(Buf I64, 3)::new`.
            if after_comma.type_arg_mode == LiteralTypeArgMode::OnlyAfterComma
                && matches!(peek_token(&after_comma), Some(TokenType::Number(_)))
            {
                after_comma.type_arg_mode = LiteralTypeArgMode::Allow;
            }
            if starts_type_atom(&after_comma) && !starts_where_subject(&after_comma) {
                stream = after_comma;
            } else {
                break;
            }
        }
    }

    if args.is_empty() {
        Ok((stream, constructor))
    } else {
        Ok((
            stream,
            ParseType::Application(TypeApplication {
                constructor: Box::new(constructor),
                args,
                span: join_spans(&constructor_span, &end_span),
            }),
        ))
    }
}

fn parse_type_atom(stream: Input) -> IResult<ParseType> {
    let token = stream.seek()?;
    match &token.token_type {
        TokenType::Type(_) => parse_named_type(stream),
        TokenType::Number(_) if stream.type_arg_mode.allows_literal() => {
            let (stream, token) = stream.consume()?;
            let TokenType::Number(text) = &token.token_type else {
                unreachable!()
            };
            let value = text.parse().map_err(|_| {
                ParseError::UnexpectedToken("valid integer literal".to_string(), token.clone())
            })?;
            Ok((
                stream,
                ParseType::ConstValue {
                    value,
                    span: token.span.clone(),
                },
            ))
        }
        TokenType::Underscore => {
            let (stream, token) = stream.consume()?;
            Ok((
                stream,
                ParseType::Hole(TypeHole {
                    span: token.span.clone(),
                }),
            ))
        }
        TokenType::TypeLambda => parse_type_lambda(stream),
        TokenType::OpenParen => parse_parenthesized_type(stream),
        TokenType::OpenBracket => parse_array_type(stream),
        TokenType::Ampersand => parse_reference_type(stream),
        TokenType::Operator(op) if op == "&&" => parse_double_reference_type(stream),
        TokenType::StuckOperator(op) if op == "*" => parse_pointer_type(stream),
        _ => Err(ParseError::UnexpectedToken(
            "type".to_string(),
            token.clone(),
        )),
    }
}

fn parse_named_type(stream: Input) -> IResult<ParseType> {
    let (stream, token) = stream.consume()?;
    let TokenType::Type(name) = &token.token_type else {
        return Err(ParseError::UnexpectedToken(
            "type".to_string(),
            token.clone(),
        ));
    };
    let inner = ParseTypeInner {
        name: name.clone(),
        generics: Vec::new(),
        span: token.span.clone(),
    };

    if matches!(peek_token(&stream), Some(TokenType::DoubleColon)) {
        let (stream, _) = TokenType::DoubleColon.process(stream)?;
        let (stream, member) = type_token_with_span(stream)?;
        return Ok((
            stream,
            ParseType::Associated {
                base: inner,
                member,
            },
        ));
    }

    Ok((stream, ParseType::Type(inner)))
}

pub fn parse_type_name(stream: Input) -> IResult<ParseTypeInner> {
    let (stream, name) = type_token_with_span(stream)?;
    Ok((
        stream,
        ParseTypeInner {
            name: name.name,
            generics: Vec::new(),
            span: name.span,
        },
    ))
}

pub fn parse_type_path_head(stream: Input) -> IResult<ParseType> {
    let (mut stream, name) = parse_type_name(stream)?;
    let constructor = ParseType::Type(name);
    let constructor_span = type_span(&constructor);
    let mut end_span = constructor_span.clone();
    let mut args = Vec::new();

    while matches!(peek_token(&stream), Some(TokenType::Type(_)))
        && !matches!(peek_nth(&stream, 1), Some(TokenType::DoubleColon))
    {
        let (next_stream, inner) = parse_type_name(stream)?;
        let arg = ParseType::Type(inner);
        end_span = type_span(&arg);
        args.push(arg);
        stream = next_stream;
        if matches!(peek_token(&stream), Some(TokenType::Coma)) {
            let (next_stream, _) = TokenType::Coma.process(stream)?;
            stream = next_stream;
        }
    }

    if args.is_empty() {
        Ok((stream, constructor))
    } else {
        Ok((
            stream,
            ParseType::Application(TypeApplication {
                constructor: Box::new(constructor),
                args,
                span: join_spans(&constructor_span, &end_span),
            }),
        ))
    }
}

fn type_token_with_span(stream: Input) -> IResult<crate::ast::Ident> {
    let (stream, token) = stream.consume()?;
    let span = token.span.clone();
    match &token.token_type {
        TokenType::Type(name) => Ok((
            stream,
            crate::ast::Ident {
                name: name.clone(),
                span,
            },
        )),
        _ => Err(ParseError::UnexpectedToken(
            "type".to_string(),
            token.clone(),
        )),
    }
}

fn parse_parenthesized_type(stream: Input) -> IResult<ParseType> {
    let (stream, (open_span, _)) = (get_span, TokenType::OpenParen).process(stream)?;
    if matches!(peek_token(&stream), Some(TokenType::CloseParen)) {
        let (stream, (close_span, _)) = (get_span, TokenType::CloseParen).process(stream)?;
        return Ok((
            stream,
            ParseType::Unit(Span::new(
                open_span.file_path,
                open_span.start,
                close_span.end,
            )),
        ));
    }

    let (mut stream, first) = parse_type(stream)?;
    if !matches!(peek_token(&stream), Some(TokenType::Coma)) {
        let (stream, _) = TokenType::CloseParen.process(stream)?;
        return Ok((stream, first));
    }

    let mut types = vec![first];
    while matches!(peek_token(&stream), Some(TokenType::Coma)) {
        let (next_stream, _) = TokenType::Coma.process(stream)?;
        stream = next_stream;
        if matches!(peek_token(&stream), Some(TokenType::CloseParen)) {
            break;
        }
        let (next_stream, ty) = parse_type(stream)?;
        types.push(ty);
        stream = next_stream;
    }
    let (stream, _) = TokenType::CloseParen.process(stream)?;
    Ok((stream, ParseType::Tuple(types)))
}

fn parse_reference_type(stream: Input) -> IResult<ParseType> {
    let (stream, _) = TokenType::Ampersand.process(stream)?;
    let (stream, is_mut) = mut_prefix.opt().process(stream)?;
    let (stream, pointee) = parse_type_application(stream)?;
    Ok((
        stream,
        ParseType::Reference {
            is_mut: is_mut.is_some(),
            pointee: Box::new(pointee),
        },
    ))
}

/// `&&T` is `& &T`, and `&&mut T` is `& &mut T`.
fn parse_double_reference_type(stream: Input) -> IResult<ParseType> {
    let (stream, _) = double_ampersand_token(stream)?;
    let (stream, is_mut) = mut_prefix.opt().process(stream)?;
    let (stream, pointee) = parse_type_application(stream)?;
    Ok((
        stream,
        ParseType::Reference {
            is_mut: false,
            pointee: Box::new(ParseType::Reference {
                is_mut: is_mut.is_some(),
                pointee: Box::new(pointee),
            }),
        },
    ))
}

fn parse_pointer_type(stream: Input) -> IResult<ParseType> {
    let (stream, _) = stuck_op("*").process(stream)?;
    let (stream, pointee) = parse_type_application(stream)?;
    Ok((stream, ParseType::Pointer(Box::new(pointee))))
}

pub fn parse_array_type(stream: Input) -> IResult<ParseType> {
    let (stream, _) = TokenType::OpenBracket.process(stream)?;
    let (stream, inner) = parse_type(stream)?;
    let (stream, result) = if is_semicolon(&stream) {
        let (stream, _) = stream.consume()?;
        let (stream, len) = parse_array_len(stream)?;
        (
            stream,
            ParseType::Array {
                inner: Box::new(inner),
                len,
            },
        )
    } else {
        (stream, ParseType::Slice(Box::new(inner)))
    };
    let (stream, _) = TokenType::CloseBracket.process(stream)?;
    Ok((stream, result))
}

pub(super) fn parse_array_len(stream: Input) -> IResult<ParseArrayLen> {
    if matches!(peek_token(&stream), Some(TokenType::Type(_))) {
        let (stream, ident) = type_token_with_span(stream)?;
        if matches!(peek_token(&stream), Some(TokenType::DoubleColon)) {
            return Err(ParseError::HardError(
                format!(
                    "an associated const such as '{}::...' cannot be an array length; only const items and const generic parameters can",
                    ident.name
                ),
                ident.span,
            ));
        }
        return Ok((stream, ParseArrayLen::Param(ident)));
    }
    let (stream, len) = primitives::int(stream)?;
    Ok((stream, ParseArrayLen::Literal(len)))
}

fn is_semicolon(stream: &Input) -> bool {
    matches!(
        stream.seek().map(|token| &token.token_type),
        Ok(TokenType::Operator(op)) if op == ";"
    ) || matches!(
        stream.seek().map(|token| &token.token_type),
        Ok(TokenType::StuckOperator(op)) if op == ";"
    )
}

fn parse_type_lambda(stream: Input) -> IResult<ParseType> {
    let (mut stream, start) = stream.consume()?;
    let mut params = Vec::new();

    loop {
        let (next_stream, param) = parse_lambda_param(stream)?;
        params.push(param);
        stream = next_stream;
        if !matches!(peek_token(&stream), Some(TokenType::Coma)) {
            break;
        }
        let (next_stream, _) = TokenType::Coma.process(stream)?;
        stream = next_stream;
    }

    let (stream, _) = TokenType::Arrow.process(stream)?;
    let body_start = stream.seek()?;
    if matches!(
        body_start.token_type,
        TokenType::Eof | TokenType::Eol | TokenType::CloseParen | TokenType::Coma
    ) {
        return Err(ParseError::UnexpectedToken(
            "type lambda body".to_string(),
            body_start.clone(),
        ));
    }
    let (stream, body) = parse_type(stream)?;
    let span = join_spans(&start.span, &type_span(&body));
    Ok((
        stream,
        ParseType::Lambda(TypeLambda {
            params,
            body: Box::new(body),
            span,
        }),
    ))
}

fn parse_lambda_param(stream: Input) -> IResult<GenericParamDecl> {
    if matches!(stream.seek()?.token_type, TokenType::OpenParen) {
        parse_parenthesized_constructor_param(stream)
    } else {
        parse_plain_generic_param(stream)
    }
}

pub fn parse_generic_param_list(mut stream: Input) -> IResult<Vec<GenericParamDecl>> {
    let mut params = Vec::new();
    if !starts_generic_param(&stream) {
        return Ok((stream, params));
    }

    loop {
        let (next_stream, param) = if matches!(stream.seek()?.token_type, TokenType::OpenBrace) {
            parse_default_generic_param(stream)?
        } else if matches!(stream.seek()?.token_type, TokenType::OpenParen) {
            parse_parenthesized_constructor_param(stream)?
        } else {
            parse_plain_generic_param(stream)?
        };
        params.push(param);
        stream = next_stream;
        if !matches!(stream.seek()?.token_type, TokenType::Coma) {
            break;
        }
        let (next_stream, _) = TokenType::Coma.process(stream)?;
        stream = next_stream;
        if !starts_generic_param(&stream) {
            break;
        }
    }
    Ok((stream, params))
}

pub(super) fn parse_default_generic_param(stream: Input) -> IResult<GenericParamDecl> {
    let start = stream.seek()?.span.clone();
    let (stream, _) = TokenType::OpenBrace.process(stream)?;
    let (stream, mut param) = if matches!(stream.seek()?.token_type, TokenType::OpenParen) {
        parse_parenthesized_constructor_param(stream)?
    } else {
        parse_constructor_param_inner(stream, true)
            .or_else(|_| parse_plain_generic_param(stream))?
    };
    let (stream, _) = TokenType::Equal.process(stream)?;
    let (stream, default) = parse_type(stream)?;
    let end = stream.seek()?.span.clone();
    let (stream, _) = TokenType::CloseBrace.process(stream)?;
    param.default = Some(Box::new(default));
    param.span = join_spans(&start, &end);
    Ok((stream, param))
}

pub fn parse_constructor_param(stream: Input) -> IResult<GenericParamDecl> {
    parse_constructor_param_inner(stream, false)
}

pub(super) fn parse_parenthesized_constructor_param(stream: Input) -> IResult<GenericParamDecl> {
    let (stream, _) = TokenType::OpenParen.process(stream)?;
    let (stream, param) = parse_constructor_param_inner(stream, true)?;
    let (stream, _) = TokenType::CloseParen.process(stream)?;
    Ok((stream, param))
}

fn parse_constructor_param_inner(
    stream: Input,
    require_parenthesized: bool,
) -> IResult<GenericParamDecl> {
    let (mut stream, name_token) = stream.consume()?;
    let TokenType::Type(name) = &name_token.token_type else {
        return Err(ParseError::UnexpectedToken(
            "type binder".to_string(),
            name_token.clone(),
        ));
    };
    let name = crate::ast::Ident {
        name: name.clone(),
        span: name_token.span.clone(),
    };
    if matches!(stream.seek()?.token_type, TokenType::Colon) {
        if !require_parenthesized {
            return Err(ParseError::UnexpectedToken(
                "parenthesized explicit kind binder".to_string(),
                stream.seek()?.clone(),
            ));
        }
        if let Some((stream, kind)) = parse_usize_kind(&stream) {
            let span = join_spans(&name.span, &kind.span);
            return Ok((
                stream,
                GenericParamDecl {
                    default: None,
                    name,
                    kind: Some(kind),
                    span,
                },
            ));
        }
        let (next_stream, _) = TokenType::Colon.process(stream)?;
        let kind_start = next_stream.seek()?;
        let (stream, kind) = parse_type(next_stream)?;
        if !is_explicit_kind_syntax(&kind) {
            return Err(ParseError::UnexpectedToken(
                "kind expression containing only 'Type' and '->'".to_string(),
                kind_start.clone(),
            ));
        }
        let span = join_spans(&name.span, &type_span(&kind));
        return Ok((
            stream,
            GenericParamDecl {
                default: None,
                name,
                kind: Some(TypeApplication {
                    constructor: Box::new(kind),
                    args: Vec::new(),
                    span: span.clone(),
                }),
                span,
            },
        ));
    }
    let mut args = Vec::new();
    if !matches!(stream.seek()?.token_type, TokenType::Underscore) {
        return Err(ParseError::UnexpectedToken(
            "'_' after constructor binder".to_string(),
            stream.seek()?.clone(),
        ));
    }

    loop {
        let (next_stream, hole) = parse_type_atom(stream)?;
        if !matches!(&hole, ParseType::Hole(_)) {
            return Err(ParseError::UnexpectedToken(
                "type hole in constructor binder".to_string(),
                stream.seek()?.clone(),
            ));
        }
        args.push(hole);
        stream = next_stream;
        if !matches!(stream.seek()?.token_type, TokenType::Coma) {
            break;
        }
        let (next_stream, _) = TokenType::Coma.process(stream)?;
        stream = next_stream;
        if !matches!(stream.seek()?.token_type, TokenType::Underscore) {
            return Err(ParseError::UnexpectedToken(
                "type hole after constructor binder comma".to_string(),
                stream.seek()?.clone(),
            ));
        }
    }

    if require_parenthesized && args.is_empty() {
        return Err(ParseError::Fail);
    }
    let application = TypeApplication {
        constructor: Box::new(ParseType::Type(ParseTypeInner {
            name: name.name.clone(),
            generics: Vec::new(),
            span: name.span.clone(),
        })),
        span: join_spans(
            &name.span,
            &type_span(args.last().expect("constructor binder arg")),
        ),
        args,
    };
    let span = application.span.clone();
    Ok((
        stream,
        GenericParamDecl {
            default: None,
            name,
            kind: Some(application),
            span,
        },
    ))
}

fn is_explicit_kind_syntax(kind: &ParseType) -> bool {
    match kind {
        ParseType::Type(inner) => inner.name == "Type" && inner.generics.is_empty(),
        ParseType::Function(types) => types.len() >= 2 && types.iter().all(is_explicit_kind_syntax),
        _ => false,
    }
}

pub fn parse_plain_generic_param(stream: Input) -> IResult<GenericParamDecl> {
    let (stream, token) = stream.consume()?;
    let span = token.span.clone();
    let TokenType::Type(name) = &token.token_type else {
        return Err(ParseError::UnexpectedToken(
            "type binder".to_string(),
            token.clone(),
        ));
    };
    let name = crate::ast::Ident {
        name: name.clone(),
        span: span.clone(),
    };
    if let Some((stream, kind)) = parse_usize_kind(&stream) {
        let span = join_spans(&span, &kind.span);
        return Ok((
            stream,
            GenericParamDecl {
                default: None,
                name,
                kind: Some(kind),
                span,
            },
        ));
    }
    Ok((
        stream,
        GenericParamDecl {
            default: None,
            name,
            kind: None,
            span,
        },
    ))
}

/// Parses `: usize` after a generic binder name, yielding the const kind syntax.
fn parse_usize_kind<'a>(stream: &Input<'a>) -> Option<(Input<'a>, TypeApplication)> {
    if !matches!(peek_token(stream), Some(TokenType::Colon)) {
        return None;
    }
    let Some(TokenType::Ident(word)) = peek_nth(stream, 1) else {
        return None;
    };
    if word != "usize" {
        return None;
    }
    let (stream, _) = TokenType::Colon.process(stream.clone()).ok()?;
    let (stream, token) = stream.consume().ok()?;
    let span = token.span.clone();
    Some((
        stream,
        TypeApplication {
            constructor: Box::new(ParseType::Type(ParseTypeInner {
                name: word,
                generics: Vec::new(),
                span: span.clone(),
            })),
            args: Vec::new(),
            span,
        },
    ))
}

fn starts_generic_param(stream: &Input) -> bool {
    matches!(
        stream.seek().map(|token| &token.token_type),
        Ok(TokenType::Type(_)) | Ok(TokenType::OpenParen) | Ok(TokenType::OpenBrace)
    )
}

fn starts_type_atom(stream: &Input) -> bool {
    match stream.seek().map(|token| &token.token_type) {
        Ok(TokenType::Type(_))
        | Ok(TokenType::Underscore)
        | Ok(TokenType::TypeLambda)
        | Ok(TokenType::OpenParen)
        | Ok(TokenType::OpenBracket)
        | Ok(TokenType::Ampersand) => true,
        Ok(TokenType::Operator(op)) => op == "&&",
        Ok(TokenType::Number(_)) => stream.type_arg_mode.allows_literal(),
        Ok(TokenType::StuckOperator(op)) => op == "*",
        _ => false,
    }
}

fn starts_where_subject(stream: &Input) -> bool {
    if !matches!(peek_token(stream), Some(TokenType::Type(_))) {
        return false;
    }
    if matches!(peek_nth(stream, 1), Some(TokenType::Colon)) {
        return true;
    }
    matches!(
        (peek_nth(stream, 1), peek_nth(stream, 2)),
        (Some(TokenType::Underscore), Some(TokenType::Colon))
    )
}

/// Compatibility parser for declaration names that still use `ParseTypeInner`.
/// New type expressions use `ParseType::Application` instead.
pub fn parse_type_inner(stream: Input) -> IResult<ParseTypeInner> {
    let (mut stream, name) = parse_type_name(stream)?;
    let mut generics = Vec::new();
    let mut end_span = name.span.clone();

    while starts_type_atom(&stream) {
        let (next_stream, generic) = if matches!(peek_token(&stream), Some(TokenType::OpenParen)) {
            parse_parenthesized_type(stream)?
        } else {
            parse_type(stream)?
        };
        end_span = type_span(&generic);
        generics.push(generic);
        stream = next_stream;
        if matches!(peek_token(&stream), Some(TokenType::Coma)) {
            let (next_stream, _) = TokenType::Coma.process(stream)?;
            stream = next_stream;
        }
    }

    Ok((
        stream,
        ParseTypeInner {
            name: name.name,
            generics,
            span: join_spans(&name.span, &end_span),
        },
    ))
}

fn type_span(ty: &ParseType) -> Span {
    ty.span()
}

fn join_spans(first: &Span, last: &Span) -> Span {
    Span {
        file_path: first.file_path.clone(),
        start: first.start,
        end: last.end,
    }
}

fn peek_token<'a>(stream: &Input<'a>) -> Option<&'a TokenType> {
    stream.seek().ok().map(|token| &token.token_type)
}

fn peek_nth(stream: &Input, index: usize) -> Option<TokenType> {
    stream
        .tokens
        .get(index)
        .map(|token| token.token_type.clone())
}
