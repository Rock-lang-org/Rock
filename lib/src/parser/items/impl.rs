use crate::{
    ast::{AssociatedTypeDef, ConstDecl, Ident, ParseType},
    lexer::TokenType,
    parser::{engine::*, parse_type, parse_type_inner, FunctionDecl, FunctionSig, Impl},
};

use super::{
    const_decl, empty_lines, function_decl, function_sig, indent, parse_constructor_param,
    parse_parenthesized_constructor_param, parse_plain_generic_param, parse_where_clause,
};

enum FnDeclOrSig {
    AssociatedType(AssociatedTypeDef),
    Const(ConstDecl),
    Decl(FunctionDecl),
    Sig(FunctionSig),
}

/// Impl and trait consts are stored as a member signature plus, when they
/// have a value, a zero-argument member body, so every phase that walks
/// members handles them as associated functions. Only const names are
/// SCREAMING_CASE type tokens (`ast::is_const_member_name`), which is how the
/// formatter and the collector tell them apart again.
pub(super) fn push_const_member(
    decl: ConstDecl,
    signatures: &mut Vec<(Ident, FunctionSig)>,
    methods: &mut Vec<(Ident, FunctionDecl)>,
) {
    if let Some(body) = decl.function_decl() {
        methods.push((decl.name.clone(), body));
    }
    signatures.push((decl.name.clone(), decl.function_sig()));
}

fn associated_type_def(stream: Input) -> IResult<AssociatedTypeDef> {
    (
        keyword("type"),
        parse_parenthesized_constructor_param
            .or(parse_constructor_param)
            .or(parse_plain_generic_param),
        TokenType::Equal,
        parse_type,
        TokenType::Eol,
    )
        .map(|(_, param, _, ty, _)| AssociatedTypeDef {
            name: param.name,
            kind: param.kind,
            ty,
        })
        .process(stream)
}

pub fn r#impl(stream: Input) -> IResult<Impl> {
    let start = stream;
    let (rest, implementation) = (
        keyword("impl"),
        parse_type_inner.map(ParseType::Type).or(parse_type),
        preceded(keyword("for"), parse_type).opt(),
        // Parse optional where clauses: `where T: Show, U: Display`
        preceded(
            keyword("where"),
            separated1(parse_where_clause, TokenType::Coma),
        )
        .opt(),
        TokenType::Eol.followed_by(empty_lines),
        indented(many(
            preceded(
                indent,
                associated_type_def
                    .map(FnDeclOrSig::AssociatedType)
                    .or(const_decl.map(FnDeclOrSig::Const))
                    .or(function_decl
                        .map(FnDeclOrSig::Decl)
                        .or(function_sig.map(FnDeclOrSig::Sig))),
            )
            .followed_by(empty_lines),
        )),
    )
        .map(|(_, name, for_, where_clauses, _, items)| {
            let mut associated_types = Vec::new();
            let mut methods = Vec::new();
            let mut signatures = Vec::new();

            for item in items {
                match item {
                    FnDeclOrSig::AssociatedType(assoc) => associated_types.push(assoc),
                    FnDeclOrSig::Const(decl) => push_const_member(decl, &mut signatures, &mut methods),
                    FnDeclOrSig::Decl(decl) => {
                        methods.push((decl.name.clone(), decl));
                    }
                    FnDeclOrSig::Sig(sig) => {
                        signatures.push((sig.name.clone(), sig));
                    }
                }
            }

            Impl {
                name,
                for_,
                associated_types,
                methods,
                signatures,
                where_clauses: where_clauses.unwrap_or_default(),
            }
        })
        .process(stream)?;
    if implementation.for_.is_some() && !matches!(implementation.name, ParseType::Type(_)) {
        return Err(ParseError::UnexpectedToken(
            "trait name before 'for'".to_string(),
            start.seek()?.clone(),
        ));
    }
    Ok((rest, implementation))
}
