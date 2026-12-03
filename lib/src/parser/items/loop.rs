use crate::parser::{engine::*, Loop};

use super::{block, disallow_multiline_fn_call, expression, get_span, parse_condition, pattern};

pub fn r#loop(stream: Input) -> IResult<Loop> {
    raw_loop.or(r#for).or(r#while).process(stream)
}

pub fn raw_loop(stream: Input) -> IResult<Loop> {
    (get_span, keyword("loop"), block)
        .map(|(span, _, body)| Loop::Loop(body, span))
        .process(stream)
}

pub fn r#while(stream: Input) -> IResult<Loop> {
    (get_span, keyword("while"), parse_condition, block)
        .map(|(span, _, condition, body)| Loop::While(condition, body, span))
        .process(stream)
}

pub fn r#for(stream: Input) -> IResult<Loop> {
    (
        get_span,
        keyword("for"),
        pattern,
        keyword("in"),
        disallow_multiline_fn_call(expression),
        block,
    )
        .map(|(span, _, ident, _, expr, body)| Loop::For(ident, expr, body, span))
        .process(stream)
}
