pub mod engine;
mod items;

use std::path::PathBuf;

pub use engine::*;
pub use items::*;

use crate::ast::tree::*;
use crate::lexer::{Lexer, TokenType};
use crate::{Config, DebugPrint};

pub fn parse_source(
    file_path: PathBuf,
    source: &str,
    config: &Config,
) -> Result<Module, ParseError> {
    let file_path_for_result = file_path.clone();
    let mut lexer = Lexer::new(file_path, source).map_err(ParseError::Lexer)?;
    let tokens = lexer.collect().map_err(ParseError::Lexer)?;

    if config.has_debug_print(DebugPrint::Tokens) {
        println!("{:#?}", tokens);
    }

    let (_, mut program) = parse_tokens(&tokens, config, module_inline)?;
    program.filepath = Some(file_path_for_result);
    Ok(program)
}

pub fn parse_module_tokens(
    tokens: &[crate::lexer::Token],
    config: &Config,
) -> Result<Module, ParseError> {
    parse_tokens(tokens, config, module_inline).map(|(_, module)| module)
}

/// Parses tokens that must form exactly one expression, such as the output of
/// a macro called in expression position.
pub fn parse_expression_tokens(
    tokens: &[crate::lexer::Token],
    config: &Config,
) -> Result<Expression, ParseError> {
    let (consumed, expr) = parse_tokens(tokens, config, expression)?;
    match tokens.get(consumed) {
        None => Ok(expr),
        Some(token) if token.token_type == TokenType::Eof => Ok(expr),
        Some(token) => Err(ParseError::HardError(
            "Expected the macro expansion to be a single expression".to_string(),
            token.span.clone(),
        )),
    }
}

pub fn parse_string(input: &str, config: &Config) -> Result<Program, ParseError> {
    parse_source(PathBuf::from("<memory>"), input, config).map(|mut module| {
        module.filepath = None;
        Program { module }
    })
}

#[cfg(test)]
mod tests;
