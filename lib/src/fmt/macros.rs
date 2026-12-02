use std::fmt::{self, Write};

use crate::{
    ast::*,
    lexer::{Span, Token, TokenType},
};

use super::{FormatContext, FormatNode};

impl FormatNode for MacroDecl {
    fn fmt_with<W: Write>(&self, context: &mut FormatContext, f: &mut W) -> fmt::Result {
        if self.exported {
            write!(f, "< ")?;
        }
        write!(f, "macro ")?;
        self.name.fmt_with(context, f)?;
        writeln!(f)?;

        for entry in &self.entries {
            entry.fmt_with(context, f)?;
        }

        Ok(())
    }
}

impl FormatNode for MacroEntry {
    fn fmt_with<W: Write>(&self, context: &mut FormatContext, f: &mut W) -> fmt::Result {
        context.increase_indent();
        context.write_indent(f)?;
        let mut spacer = Spacer::default();
        write_fragments(&self.defs, true, context, &mut spacer, f)?;
        writeln!(f, " =>")?;

        context.increase_indent();
        let mut spacer = Spacer::default();
        write_fragments(&self.body, false, context, &mut spacer, f)?;
        if !matches!(spacer.prev, Prev::LineStart) {
            writeln!(f)?;
        }
        context.decrease_indent();
        context.decrease_indent();

        Ok(())
    }
}

impl FormatNode for MacroInvoc {
    fn fmt_with<W: Write>(&self, context: &mut FormatContext, f: &mut W) -> fmt::Result {
        write!(f, "%")?;
        self.name.fmt_with(context, f)?;
        let mut spacer = Spacer {
            prev: Prev::Other,
            prev_end: Some(self.name.span.end),
        };
        for arg in &self.args {
            spacer.token(context, arg, f)?;
        }
        Ok(())
    }
}

/// Macro tokens are reparsed from text, so the printed spacing must lex
/// back to the same tokens: written whitespace is kept as one space, and the
/// lexer's spacing rules (operators, dots) win over the source.
#[derive(Default)]
struct Spacer {
    prev: Prev,
    prev_end: Option<usize>,
}

#[derive(Clone, Copy, Default)]
enum Prev {
    #[default]
    LineStart,
    /// Lexed as an operator only when followed by whitespace.
    Operator,
    /// Must stay attached to what follows.
    Glued,
    Other,
}

impl Spacer {
    fn write<W: Write>(
        &mut self,
        f: &mut W,
        text: &str,
        kind: Option<&TokenType>,
        span: Option<&Span>,
    ) -> fmt::Result {
        use TokenType::*;
        let separate = match (self.prev, kind) {
            (Prev::LineStart, _) | (_, Some(Eol | Eof | Dot | SpacedDot | Indent(_))) => false,
            (Prev::Operator, _) => true,
            (Prev::Glued, _) => false,
            (Prev::Other, _) => match (self.prev_end, span) {
                (Some(end), Some(span)) if span.start >= end => span.start > end,
                _ => true,
            },
        };
        if separate {
            f.write_char(' ')?;
        }
        f.write_str(text)?;
        self.prev = match kind {
            Some(Eol | Indent(_)) => Prev::LineStart,
            Some(Operator(_)) => Prev::Operator,
            Some(StuckOperator(_) | Dot | SpacedDot | DoubleColon) => Prev::Glued,
            _ => Prev::Other,
        };
        self.prev_end = span.map(|span| span.end);
        Ok(())
    }

    fn token<W: Write>(
        &mut self,
        context: &FormatContext,
        token: &Token,
        f: &mut W,
    ) -> fmt::Result {
        match token.token_type {
            TokenType::Eof => Ok(()),
            // Body indentation is stored relative to the body's own level.
            TokenType::Indent(level) => {
                let mut indent = String::new();
                context.write_indent(&mut indent)?;
                indent.extend(std::iter::repeat_n(' ', level as usize));
                self.write(f, &indent, Some(&token.token_type), None)
            }
            // `TokenType`'s text drops these sigils.
            TokenType::NativeOperator(ref name) => self.write(
                f,
                &format!("~{name}"),
                Some(&token.token_type),
                Some(&token.span),
            ),
            TokenType::MacroInvoc(ref name) => self.write(
                f,
                &format!("%{name}"),
                Some(&token.token_type),
                Some(&token.span),
            ),
            TokenType::MacroVar(ref name) => self.write(
                f,
                &format!("${name}"),
                Some(&token.token_type),
                Some(&token.span),
            ),
            _ => self.write(
                f,
                &token.token_type.to_string(),
                Some(&token.token_type),
                Some(&token.span),
            ),
        }
    }
}

fn write_fragments<W: Write>(
    fragments: &[MacroFragment],
    head: bool,
    context: &FormatContext,
    spacer: &mut Spacer,
    f: &mut W,
) -> fmt::Result {
    for fragment in fragments {
        let (ident, kind) = match fragment {
            MacroFragment::Token(token) => {
                spacer.token(context, token, f)?;
                continue;
            }
            MacroFragment::Repetition(inner) => {
                spacer.write(f, "$(", None, None)?;
                spacer.prev_end = None;
                write_fragments(inner, head, context, spacer, f)?;
                spacer.write(f, ")*", None, None)?;
                continue;
            }
            MacroFragment::Ident(ident) => (ident, "ident"),
            MacroFragment::Expr(ident) => (ident, "expr"),
            MacroFragment::Type(ident) => (ident, "ty"),
        };
        if head {
            spacer.write(
                f,
                &format!("${}:{kind}", ident.name),
                None,
                Some(&ident.span),
            )?;
            spacer.prev_end = None;
        } else {
            spacer.write(f, &format!("${}", ident.name), None, Some(&ident.span))?;
        }
    }
    Ok(())
}
