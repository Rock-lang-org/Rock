use crate::parser::*;

// does not consume any tokens
pub fn not<P: Parser>(mut parser: P) -> impl FnMut(Input) -> IResult<()> {
    move |stream: Input| {
        if let Ok((stream, _)) = parser.process(stream) {
            Err(stream.unexpected(|| "not".to_string(), &stream.tokens[0]))
        } else {
            Ok((stream, ()))
        }
    }
}
