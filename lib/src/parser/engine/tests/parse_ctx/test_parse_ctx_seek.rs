use crate::parser::engine::tests::common::*;

#[test]
fn test_parse_ctx_seek() {
    let ctx = make_ctx("foo bar");

    let result = ctx.seek();
    assert!(result.is_ok());

    let token = result.unwrap();
    assert!(matches!(
        token.token_type,
        crate::lexer::TokenType::Ident(_)
    ));

    // Seek should not consume the token
    assert_eq!(ctx.len(), 2);
}

#[test]
fn test_parse_ctx_seek_nth_at_len_returns_unexpected_eof() {
    let ctx = make_ctx("foo bar");
    let len = ctx.len();

    assert!(ctx.seek_nth(len - 1).is_ok());
    assert!(matches!(
        ctx.seek_nth(len),
        Err(crate::parser::ParseError::UnexpectedEOF(_))
    ));
    assert!(matches!(
        ctx.seek_nth(len + 1),
        Err(crate::parser::ParseError::UnexpectedEOF(_))
    ));
}
