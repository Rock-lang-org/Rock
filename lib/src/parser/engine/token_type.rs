use crate::lexer::TokenType;

use super::{parser_trait::Parser, IResult, Input};

fn token_type_description(tt: &TokenType) -> String {
    match tt {
        TokenType::Ident(_) => "identifier".to_string(),
        TokenType::Type(_) => "type".to_string(),
        TokenType::Number(_) => "number".to_string(),
        TokenType::Float(_) => "float".to_string(),
        TokenType::Operator(s) => format!("operator '{}'", s),
        TokenType::Comment(_) => "comment".to_string(),
        TokenType::StuckOperator(s) => format!("operator '{}'", s),
        TokenType::NativeOperator(s) => format!("native operator '{}'", s),
        TokenType::Keyword(s) => format!("keyword '{}'", s),
        TokenType::MacroVar(_) => "macro variable".to_string(),
        TokenType::MacroInvoc(_) => "macro invocation".to_string(),
        TokenType::MacroRepeatOpen => "'$('".to_string(),
        TokenType::MacroRepeatClose => "')'".to_string(),
        TokenType::Equal => "'='".to_string(),
        TokenType::OpenParen => "'('".to_string(),
        TokenType::CloseParen => "')'".to_string(),
        TokenType::OpenBracket => "'['".to_string(),
        TokenType::CloseBracket => "']'".to_string(),
        TokenType::OpenBrace => "'{'".to_string(),
        TokenType::CloseBrace => "'}'".to_string(),
        TokenType::Char(_) => "character literal".to_string(),
        TokenType::String(_) => "string literal".to_string(),
        TokenType::Arrow => "'->'".to_string(),
        TokenType::UnitArrow => "'!->'".to_string(),
        TokenType::CurriedArrow => "'~>'".to_string(),
        TokenType::TypeLambda => "'\\'".to_string(),
        TokenType::FatArrow => "'=>'".to_string(),
        TokenType::Coma => "','".to_string(),
        TokenType::Colon => "':'".to_string(),
        TokenType::DoubleColon => "'::'".to_string(),
        TokenType::Dot => "'.'".to_string(),
        TokenType::DoubleDot => "'..'".to_string(),
        TokenType::DoubleDotEqual => "'..='".to_string(),
        TokenType::SpacedDot => "spaced dot".to_string(),
        TokenType::Caret => "'^'".to_string(),
        TokenType::Tilde => "'~'".to_string(),
        TokenType::Arobase => "'@'".to_string(),
        TokenType::Interogation => "'?'".to_string(),
        TokenType::Ampersand => "'&'".to_string(),
        TokenType::Indent(level) => format!("indent level {}", level),
        TokenType::Underscore => "'_'".to_string(),
        TokenType::Eol => "newline".to_string(),
        TokenType::Eof => "end of file".to_string(),
    }
}

/// Matches a keyword or operator token by its `&'static str` spelling, so
/// building the parser does not allocate the way `TokenType::Keyword(String)`
/// does. Produces no output.
#[derive(Clone, Copy, Debug)]
pub enum StaticToken {
    Keyword(&'static str),
    Operator(&'static str),
    StuckOperator(&'static str),
}

/// Parser for the keyword `name`.
pub fn keyword(name: &'static str) -> StaticToken {
    StaticToken::Keyword(name)
}

/// Parser for the spaced operator `name`.
pub fn op(name: &'static str) -> StaticToken {
    StaticToken::Operator(name)
}

/// Parser for the operator `name` stuck to the following token.
pub fn stuck_op(name: &'static str) -> StaticToken {
    StaticToken::StuckOperator(name)
}

impl StaticToken {
    fn matches(self, token_type: &TokenType) -> bool {
        match (self, token_type) {
            (Self::Keyword(want), TokenType::Keyword(got))
            | (Self::Operator(want), TokenType::Operator(got))
            | (Self::StuckOperator(want), TokenType::StuckOperator(got)) => want == got,
            _ => false,
        }
    }

    fn description(self) -> String {
        match self {
            Self::Keyword(name) => format!("keyword '{}'", name),
            Self::Operator(name) | Self::StuckOperator(name) => format!("operator '{}'", name),
        }
    }
}

impl Parser for StaticToken {
    type Output = ();

    fn process<'a>(&mut self, stream: Input<'a>) -> IResult<'a, ()> {
        let (stream, token) = stream.consume()?;

        if self.matches(&token.token_type) {
            Ok((stream, ()))
        } else {
            Err(stream.unexpected(|| self.description(), token))
        }
    }
}

impl Parser for TokenType {
    type Output = Self;

    fn process<'a>(&mut self, stream: Input<'a>) -> IResult<'a, Self> {
        let (stream, token) = stream.consume()?;

        if token.token_type == *self {
            Ok((stream, self.clone()))
        } else {
            Err(stream.unexpected(|| token_type_description(self), token))
        }
    }
}
