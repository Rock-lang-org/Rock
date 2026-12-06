use crate::{
    ast::{ConstDecl, Ident},
    lexer::TokenType,
    parser::{engine::*, expression, parse_type},
};

/// Whether `name` is a valid const name: SCREAMING_CASE (uppercase ASCII
/// letters and digits in `_`-separated words) and at least two characters.
///
/// One-letter names are refused because a single uppercase letter in a
/// signature introduces an implicit generic parameter: a `const N` would
/// silently turn `[U8; N]` from a generic length into a fixed one.
pub fn is_const_name(name: &str) -> bool {
    name.len() >= 2
        && name.starts_with(|ch: char| ch.is_ascii_uppercase())
        && name.split('_').all(|word| {
            !word.is_empty()
                && word
                    .chars()
                    .all(|ch| ch.is_ascii_uppercase() || ch.is_ascii_digit())
        })
}

fn const_name(stream: Input) -> IResult<Ident> {
    let (rest, token) = stream.consume()?;
    let name = match &token.token_type {
        TokenType::Type(name) | TokenType::Ident(name) => name.clone(),
        TokenType::Eof => return Err(ParseError::UnexpectedEOF(token.span.clone())),
        _ => {
            return Err(ParseError::HardError(
                "expected a const name after 'const'".to_string(),
                token.span.clone(),
            ))
        }
    };
    if !is_const_name(&name) {
        let message = if name.len() == 1 && name.starts_with(|ch: char| ch.is_ascii_uppercase()) {
            format!(
                "const name '{name}' is too short: single uppercase letters are reserved for implicit generic parameters; use at least two characters, such as '{name}_MAX'"
            )
        } else {
            format!(
                "const name '{name}' must be SCREAMING_CASE (uppercase letters, digits and underscores, such as 'MAX_LEN')"
            )
        };
        return Err(ParseError::HardError(message, token.span.clone()));
    }
    Ok((
        rest,
        Ident {
            name,
            span: token.span.clone(),
        },
    ))
}

/// `const NAME: Type = value` or, in a trait, `const NAME: Type`.
///
/// `requires_value` is false only for trait members, where the value is an
/// optional default.
fn parse_const_decl(stream: Input, requires_value: bool) -> IResult<ConstDecl> {
    let (stream, keyword_token) = stream.consume()?;
    if !matches!(&keyword_token.token_type, TokenType::Keyword(word) if word == "const") {
        return Err(ParseError::Fail);
    }
    let span = keyword_token.span.clone();
    let (stream, name) = const_name(stream)?;
    let (stream, _) = TokenType::Colon.process(stream).map_err(|_| {
        ParseError::HardError(
            format!("expected ': Type' after const name '{}'", name.name),
            name.span.clone(),
        )
    })?;
    let (stream, ty) = parse_type(stream)?;
    let (stream, value) = if matches!(stream.seek()?.token_type, TokenType::Equal) {
        let (stream, _) = TokenType::Equal.process(stream)?;
        let (stream, value) = expression(stream)?;
        (stream, Some(value))
    } else {
        (stream, None)
    };
    if value.is_none() && requires_value {
        return Err(ParseError::HardError(
            format!(
                "const '{}' needs a value: write 'const {}: Type = value'",
                name.name, name.name
            ),
            name.span.clone(),
        ));
    }
    let (stream, _) = TokenType::Eol.process(stream)?;
    Ok((
        stream,
        ConstDecl {
            name,
            ty,
            value,
            exported: false,
            span,
        },
    ))
}

pub fn const_decl(stream: Input) -> IResult<ConstDecl> {
    parse_const_decl(stream, true)
}

/// A trait member const, whose value is an optional default.
pub fn trait_const_decl(stream: Input) -> IResult<ConstDecl> {
    parse_const_decl(stream, false)
}
