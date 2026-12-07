use std::path::PathBuf;

use crate::lexer::{span::Span, Token, TokenType};

pub const KEYWORDS: [&str; 28] = [
    "struct", "enum", "trait", "impl", "if", "then", "else", "for", "in", "while", "loop", "macro",
    "true", "false", "return", "continue", "break", "infix", "mod", "extern", "match", "unsafe",
    "type", "mut", "where", "as", "do", "const",
];
pub const OPERATORS_CHARS: [char; 14] = [
    '+', '-', '*', '/', '%', '=', '!', '<', '>', '$', '|', '&', ';', '^',
];

#[derive(Debug, Clone)]
pub enum LexerError {
    UnknownToken(char, Span),
}

pub struct Lexer<'src> {
    file_path: crate::lexer::SourcePath,
    input: &'src str,
    position: usize,
    /// Whether the last emitted token was an indent; `None` before the first.
    last_token_was_indent: Option<bool>,
    /// true by default, is turned off for the parser unit tests
    add_empty_newline_at_end: bool,
    /// tracks whether a comment was just skipped (for EOL skipping)
    after_comment: bool,
}

impl<'src> Lexer<'src> {
    pub fn new(file_path: PathBuf, input: &'src str) -> Result<Self, LexerError> {
        Ok(Lexer {
            file_path: file_path.into(),
            input,
            position: 0,
            last_token_was_indent: None,
            add_empty_newline_at_end: true,
            after_comment: false,
        })
    }

    pub fn next(&mut self) -> Result<Token, LexerError> {
        let token = self.match_current_char()?;

        self.position = token.span.end;

        // Check if we need to skip this token
        let should_skip = if let TokenType::Comment(_) = token.token_type {
            true
        } else if let TokenType::Eol = token.token_type {
            // Skip EOL if a comment was just skipped
            self.after_comment
        } else if let TokenType::Indent(_) = token.token_type {
            // Look ahead to see if this indent is followed by a comment
            // If so, skip the indent (but not if this is the very first token)
            if self.last_token_was_indent.is_none() && !self.after_comment {
                false // Don't skip the first token
            } else {
                let next_pos = token.span.end;
                let saved_pos = self.position;
                self.position = next_pos;

                if let Ok(next_token) = self.match_current_char() {
                    self.position = saved_pos; // Restore position
                    matches!(next_token.token_type, TokenType::Comment(_))
                } else {
                    self.position = saved_pos; // Restore position
                    false
                }
            }
        } else {
            false
        };

        if should_skip {
            if matches!(token.token_type, TokenType::Comment(_)) {
                self.after_comment = !self.comment_has_code_before(token.span.start);
            } else if matches!(token.token_type, TokenType::Eol) {
                self.after_comment = false;
            }
            return self.next();
        }

        self.after_comment = false;

        self.last_token_was_indent = Some(matches!(token.token_type, TokenType::Indent(_)));
        Ok(token)
    }

    pub fn collect(&mut self) -> Result<Vec<Token>, LexerError> {
        let mut tokens = Vec::new();

        loop {
            let token = self.next()?;

            if token.token_type == TokenType::Eof {
                break;
            }

            tokens.push(token);
        }

        if self.add_empty_newline_at_end {
            if let Some(token) = tokens.last() {
                if token.token_type != TokenType::Eol {
                    // Finish the current line
                    tokens.push(self.token(TokenType::Eol, 1));
                }
            }
            // add an empty line at the end of the file
            tokens.push(self.token(TokenType::Indent(0), 0));
            tokens.push(self.token(TokenType::Eol, 1));
        }

        tokens.push(Token {
            token_type: TokenType::Eof,
            span: Span {
                file_path: self.file_path.clone(),
                start: self.input.len(),
                end: self.input.len(),
            },
        });

        Ok(tokens)
    }

    fn comment_has_code_before(&self, comment_start: usize) -> bool {
        let line_start = self.input[..comment_start]
            .rfind('\n')
            .map(|index| index + 1)
            .unwrap_or(0);
        let line_prefix = &self.input[line_start..comment_start];
        Self::line_prefix_has_code(line_prefix)
    }

    fn line_prefix_has_code(prefix: &str) -> bool {
        let mut index = 0;
        while index < prefix.len() {
            let rest = &prefix[index..];
            if rest.starts_with("//") {
                return false;
            }
            if rest.starts_with("/*") {
                let Some(close) = rest[2..].find("*/") else {
                    return false;
                };
                index += 2 + close + 2;
                continue;
            }

            let ch = rest
                .chars()
                .next()
                .expect("index should be on char boundary");
            if !ch.is_whitespace() {
                return true;
            }
            index += ch.len_utf8();
        }

        false
    }

    fn span(&self, len: usize) -> Span {
        Span {
            file_path: self.file_path.clone(),
            start: self.position,
            end: self.position + len,
        }
    }

    fn token(&self, token_type: TokenType, len: usize) -> Token {
        Token {
            token_type,
            span: self.span(len),
        }
    }

    fn match_current_char(&mut self) -> Result<Token, LexerError> {
        // Handle the space dot
        if self.current_char() == ' '
            && self.peek(1) == '.'
            && self.peek(2) != '.'
            // special case to differenciate the dot operator
            && self.peek(2) != ' '
        {
            return Ok(self.token(TokenType::SpacedDot, 2));
        }

        // Skip whitespace except when in the start of the file for indentation
        if self.prev_char() != '\n' && self.position != 0 || self.position == self.input.len() {
            self.skip_whitespace();
        } else if self.last_token_was_indent != Some(true) {
            return Ok(self.indent());
        }

        let token = match self.current_char() {
            '\n' => self.token(TokenType::Eol, 1),
            // Windows line ending: one Eol covering both bytes.
            '\r' if self.peek(1) == '\n' => self.token(TokenType::Eol, 2),
            '!' if self.peek(1) == '-' && self.peek(2) == '>' => {
                self.token(TokenType::UnitArrow, 3)
            }
            '-' if self.peek(1) == '>' => self.token(TokenType::Arrow, 2),
            '~' if self.peek(1) == '>' => self.token(TokenType::CurriedArrow, 2),
            '\\' => self.token(TokenType::TypeLambda, 1),
            '=' if self.peek(1) == '>' => self.token(TokenType::FatArrow, 2),
            '$' if self.peek(1).is_alphabetic() => self.macro_var(),
            '$' if self.peek(1) == '(' => self.token(TokenType::MacroRepeatOpen, 2),
            ')' if self.peek(1) == '*' => self.token(TokenType::MacroRepeatClose, 2),
            '%' if self.peek(1).is_alphabetic() && self.peek(1).is_lowercase() => {
                self.macro_invoc()
            }
            // `&^*ptr` is a compact mutable reborrow: a caret stuck to `&`
            // stays the mutability marker rather than starting an operator.
            '^' if !OPERATORS_CHARS.contains(&self.peek(1))
                || self.starts_macro_fragment(1)
                || (self.position > 0 && self.input.as_bytes()[self.position - 1] == b'&') =>
            {
                self.token(TokenType::Caret, 1)
            }
            '~' if self.peek(1).is_alphabetic() && self.peek(1).is_uppercase() => {
                self.native_operator()
            }
            '~' => self.token(TokenType::Tilde, 1),
            '/' if self.peek(1) == '/' => self.comment_eol(),
            '/' if self.peek(1) == '*' => self.comment(),
            '&' if self.peek(1) == '&' => self.token(TokenType::Operator("&&".to_string()), 2),
            '&' if matches!(self.peek(1), '*' | '^' | '-' | '!')
                || !OPERATORS_CHARS.contains(&self.peek(1))
                || self.starts_macro_fragment(1) =>
            {
                self.token(TokenType::Ampersand, 1)
            }
            c if OPERATORS_CHARS.contains(&c) => self.operator(),
            '(' => self.token(TokenType::OpenParen, 1),
            ')' => self.token(TokenType::CloseParen, 1),
            '[' => self.token(TokenType::OpenBracket, 1),
            ']' => self.token(TokenType::CloseBracket, 1),
            '{' => self.token(TokenType::OpenBrace, 1),
            '}' => self.token(TokenType::CloseBrace, 1),
            ',' => self.token(TokenType::Coma, 1),
            ':' if self.peek(1) == ':' => self.token(TokenType::DoubleColon, 2),
            ':' => self.token(TokenType::Colon, 1),
            '.' if self.peek(1) == ' ' => self.operator(),
            '.' if self.peek(1) == '.' && self.peek(2) == '=' => {
                self.token(TokenType::DoubleDotEqual, 3)
            }
            '.' if self.peek(1) == '.' => self.token(TokenType::DoubleDot, 2),
            '.' => self.token(TokenType::Dot, 1),
            '?' => self.token(TokenType::Interogation, 1),
            '\'' => self.quoted('\'')?,
            '"' => self.quoted('"')?,
            '@' => self.token(TokenType::Arobase, 1),
            '_' if self.peek(1).is_alphanumeric() || self.peek(1) == '_' => {
                self.ident_or_keyword_or_type()
            }
            '_' => self.token(TokenType::Underscore, 1),
            c if c.is_alphabetic() => self.ident_or_keyword_or_type(),
            c if c.is_ascii_digit() => self.number(),
            '\0' => self.token(TokenType::Eof, 1),
            c => return Err(LexerError::UnknownToken(c, self.span(c.len_utf8()))),
        };

        Ok(token)
    }

    fn operator(&self) -> Token {
        let start = self.position;
        let mut end = self.position;

        if self.peek(0) == '.' {
            end += 1;
        } else {
            while OPERATORS_CHARS.contains(&self.peek(end - start))
                && !self.starts_macro_fragment(end - start)
            {
                end += 1;
            }
        }

        // Postfix `!` calls chain: `make!!` is `make!` called again, not the
        // operator `!!`. Only a run of `!` stuck to the end of an operand splits;
        // prefix `!!x` and runs like `!=` keep their operator.
        if end - start > 1 && self.input[start..end].bytes().all(|byte| byte == b'!') && {
            let prev = self.prev_char();
            Self::is_name_char(prev) || matches!(prev, ')' | ']' | '!')
        } {
            end = start + 1;
        }

        if self.input[start..end] == *"=" {
            self.token(TokenType::Equal, 1)
        } else if self.input.len() > 2 && self.input[0..2] == *". " {
            self.token(TokenType::Operator(self.input[0..1].to_string()), 2)
        } else if self.input.len() > end + 1
            && (self.input[end..end + 1] == *" " || self.input[end..end + 1] == *"\n")
        {
            self.token(
                TokenType::Operator(self.input[start..end].to_string()),
                end - start,
            )
        } else {
            self.token(
                TokenType::StuckOperator(self.input[start..end].to_string()),
                end - start,
            )
        }
    }

    fn starts_macro_fragment(&self, n: usize) -> bool {
        self.peek(n) == '$' && (self.peek(n + 1).is_alphabetic() || self.peek(n + 1) == '(')
    }

    /// Byte offset, relative to the current position, of the first character
    /// at or after `from` (also a byte offset) that does not satisfy `accept`.
    fn scan_while(&self, from: usize, accept: impl Fn(char) -> bool) -> usize {
        let rest = &self.input[self.position + from..];
        from + rest
            .char_indices()
            .find(|&(_, ch)| !accept(ch))
            .map_or(rest.len(), |(offset, _)| offset)
    }

    fn is_name_char(ch: char) -> bool {
        ch.is_alphanumeric() || ch == '_'
    }

    fn ident_or_keyword_or_type(&self) -> Token {
        let len = self.scan_while(0, Self::is_name_char);
        let ident = self.input[self.position..self.position + len].to_string();

        if self.current_char().is_uppercase() {
            self.token(TokenType::Type(ident), len)
        } else if KEYWORDS.contains(&ident.as_str()) {
            self.token(TokenType::Keyword(ident), len)
        } else {
            self.token(TokenType::Ident(ident), len)
        }
    }

    /// Lexes a one-character sigil (`$`, `%`, `~`) followed by a name.
    fn sigil_name(&self) -> (String, usize) {
        let len = self.scan_while(1, Self::is_name_char);
        (
            self.input[self.position + 1..self.position + len].to_string(),
            len,
        )
    }

    fn macro_var(&self) -> Token {
        let (name, len) = self.sigil_name();
        self.token(TokenType::MacroVar(name), len)
    }

    // Comment lengths are byte offsets: comments may contain any UTF-8 text.
    fn comment_eol(&self) -> Token {
        let rest = &self.input[self.position..];
        let mut len = rest.find('\n').unwrap_or(rest.len());
        // Leave a CRLF's `\r` to the following Eol token.
        if rest[..len].ends_with('\r') {
            len -= 1;
        }

        self.token(TokenType::Comment(String::new()), len)
    }

    fn comment(&self) -> Token {
        let rest = &self.input[self.position..];
        let len = rest[2..].find("*/").map_or(rest.len(), |offset| offset + 4);

        self.token(TokenType::Comment(String::new()), len)
    }

    fn macro_invoc(&self) -> Token {
        let (name, len) = self.sigil_name();
        self.token(TokenType::MacroInvoc(name), len)
    }

    fn native_operator(&self) -> Token {
        let len = self.scan_while(1, |ch| {
            ch.is_alphabetic() || ch.is_ascii_digit() || ch == '_'
        });
        let name = self.input[self.position + 1..self.position + len].to_string();
        self.token(TokenType::NativeOperator(name), len)
    }

    fn number(&self) -> Token {
        let start = self.position;
        let mut end = self.position;

        while self.peek(end - start).is_ascii_digit() {
            end += 1;
        }

        // A number right after an access dot (`pair.1.0`) is a tuple index:
        // stop before its `.` so `1.0` lexes as two indices, not a float.
        // Range dots (`0..1.0`) still allow a float.
        let bytes = self.input.as_bytes();
        let after_access_dot =
            start >= 1 && bytes[start - 1] == b'.' && (start < 2 || bytes[start - 2] != b'.');

        if !after_access_dot && self.peek(end - start) == '.' {
            let old_end = end;
            end += 1;

            while self.peek(end - start).is_ascii_digit() {
                end += 1;
            }
            if end > old_end + 1 {
                return self.token(
                    TokenType::Float(self.input[start..end].to_string()),
                    end - start,
                );
            } else {
                end = old_end;
            }
        }

        self.token(
            TokenType::Number(self.input[start..end].to_string()),
            end - start,
        )
    }

    fn quoted(&self, quote: char) -> Result<Token, LexerError> {
        let start = self.position + 1;
        let mut escaped = false;
        // Token spans use byte offsets, even when literal contents are Unicode.
        for (offset, ch) in self.input[start..].char_indices() {
            if escaped {
                escaped = false;
            } else if ch == '\\' {
                escaped = true;
            } else if ch == quote {
                let value = self.input[start..start + offset].to_owned();
                let kind = if quote == '\'' {
                    TokenType::Char(value)
                } else {
                    TokenType::String(value)
                };
                return Ok(self.token(kind, offset + 2));
            }
        }
        Err(LexerError::UnknownToken(
            quote,
            self.span(self.input.len() - self.position),
        ))
    }

    fn indent(&mut self) -> Token {
        let start = self.position;
        let mut end = self.position;

        while self.peek(end - start).is_whitespace() && !self.line_end_at(end - start) {
            end += 1;
        }

        let indent_level = if self.line_end_at(end - start) {
            0
        } else {
            end - start
        };

        self.token(TokenType::Indent(indent_level as u8), end - start)
    }

    fn skip_whitespace(&mut self) {
        while self.current_char().is_whitespace() && !self.line_end_at(0) {
            self.position += self.current_char().len_utf8();
        }
    }

    /// Whether a line ending (`\n` or `\r\n`) starts `n` chars ahead.
    fn line_end_at(&self, n: usize) -> bool {
        match self.peek(n) {
            '\n' => true,
            '\r' => self.peek(n + 1) == '\n',
            _ => false,
        }
    }

    fn current_char(&self) -> char {
        self.input[self.position..].chars().next().unwrap_or('\0')
    }

    fn prev_char(&self) -> char {
        self.input[..self.position]
            .chars()
            .next_back()
            .unwrap_or('\0')
    }

    fn peek(&self, n: usize) -> char {
        self.input[self.position..].chars().nth(n).unwrap_or('\0')
    }
}

#[cfg(test)]
mod tests;
