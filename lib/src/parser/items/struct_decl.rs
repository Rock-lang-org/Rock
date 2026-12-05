use crate::parser::{engine::*, StructDecl, StructDeclField, TokenType};

use super::{
    empty_lines, expression, ident, indent, parse_generic_param_list, parse_type, parse_type_name,
};

pub fn struct_decl(stream: Input) -> IResult<StructDecl> {
    (
        keyword("struct"),
        parse_type_name,
        parse_generic_param_list,
        TokenType::Eol.followed_by(empty_lines),
        indented(many(struct_decl_field.followed_by(empty_lines))),
    )
        .map(|(_, name, generic_params, _, fields)| StructDecl {
            name,
            generic_params,
            fields,
            exported: false,
            language_item: None,
        })
        .process(stream)
}

pub fn struct_decl_field(stream: Input) -> IResult<StructDeclField> {
    (
        indent,
        op("<").opt(),
        ident,
        TokenType::Colon,
        parse_type,
        (TokenType::Equal, expression).opt(),
        TokenType::Eol,
    )
        .map(|(_, public, name, _, ty, expr_opt, _)| StructDeclField {
            name,
            ty,
            public: public.is_some(),
            default: expr_opt.map(|(_, expr)| expr),
        })
        .process(stream)
}
