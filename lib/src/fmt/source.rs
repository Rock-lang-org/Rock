use std::path::Path;

use crate::{
    ast::TopLevel,
    lexer::{Lexer, Token, TokenType},
    parser::{self, ParseCtx, ParseError, SourceItem, SourceItemKind},
    Config,
};

/// Format written syntax before target selection or desugaring. Source tokens
/// retain information the semantic AST cannot reproduce (including the order
/// of impl members, literal spellings, and whitespace-sensitive operators).
pub fn format_source(path: &Path, source: &str, config: &Config) -> Result<String, ParseError> {
    let tokens = Lexer::new(path.to_owned(), source)
        .and_then(|mut lexer| lexer.collect())
        .map_err(ParseError::Lexer)?;
    let error_tracker = parser::ParseErrorTracker::new();
    let ctx = ParseCtx::from(&tokens, config).with_error_tracker(&error_tracker);
    let (_, items) = parser::file_items(ctx).map_err(|err| error_tracker.best_error(err))?;
    let mut ordered = Vec::new();
    source_order(&items, 0, &mut ordered);
    let code: Vec<_> = tokens
        .iter()
        .filter(|t| {
            !matches!(
                t.token_type,
                TokenType::Indent(_) | TokenType::Eol | TokenType::Eof
            )
        })
        .collect();
    let mut remaining = code.as_slice();
    let mut output = String::new();
    let mut end = 0;
    for (index, &(item, depth)) in ordered.iter().enumerate() {
        let next = ordered
            .get(index + 1)
            .map_or(source.len(), |(i, _)| i.span.start);
        let count = remaining.partition_point(|t| t.span.start < next);
        let (tokens, rest) = remaining.split_at(count);
        remaining = rest;
        let first = tokens.first().expect("parsed item has a head").span.start;
        write_prefix(&source[end..first], depth * ctx.indent_step, &mut output);
        end = tokens.last().unwrap().span.end;
        write_item(source, tokens, &item.kind, &mut output);
    }
    output.push_str(&source[end..]);
    if !output.is_empty() && !output.ends_with('\n') {
        output.push('\n');
    }
    Ok(output)
}

#[cfg(test)]
mod tests;

fn source_order<'a>(
    items: &'a [SourceItem],
    depth: usize,
    ordered: &mut Vec<(&'a SourceItem, usize)>,
) {
    for item in items {
        ordered.push((item, depth));
        if let SourceItemKind::Cfg(_, body) = &item.kind {
            source_order(body, depth + 1, ordered);
        }
    }
}

// Keep a leading block comment on its own line, including when its closing
// delimiter is on the line on which the declaration starts.
fn write_prefix(gap: &str, indent: usize, output: &mut String) {
    let trimmed = gap.trim_end_matches([' ', '\t']);
    if trimmed.ends_with("*/") {
        output.push_str(trimmed);
        output.push('\n');
        output.extend(std::iter::repeat_n(' ', indent));
    } else {
        output.push_str(gap);
    }
}

fn write_item(source: &str, tokens: &[&Token], kind: &SourceItemKind, output: &mut String) {
    let style = match kind {
        SourceItemKind::Cfg(..) => ItemStyle::Cfg,
        SourceItemKind::Decl(TopLevel::Extern(_) | TopLevel::FunctionSig(_)) => {
            ItemStyle::Signature
        }
        SourceItemKind::Decl(TopLevel::MacroDecl(_) | TopLevel::MacroInvoc(_)) => ItemStyle::Macro,
        _ if tokens
            .iter()
            .any(|t| matches!(t.token_type, TokenType::MacroInvoc(_))) =>
        {
            ItemStyle::Macro
        }
        _ => ItemStyle::Ordinary,
    };
    let collapse = if matches!(kind, SourceItemKind::Decl(TopLevel::FunctionDecl(_)))
        && style != ItemStyle::Macro
    {
        simple_body(source, tokens)
    } else {
        None
    };
    for (index, token) in tokens.iter().enumerate() {
        if index > 0 {
            let prev = tokens[index - 1];
            let gap = &source[prev.span.end..token.span.start];
            if collapse.is_some_and(|(body, _)| body == index) {
                output.push(' ');
            } else {
                output.push_str(spacing(gap, &prev.token_type, &token.token_type, style));
            }
        }
        output.push_str(&source[token.span.start..token.span.end]);
    }
    if let Some((_, intervening_lines)) = collapse {
        output.push_str(intervening_lines);
    }
}

#[derive(Clone, Copy, PartialEq)]
enum ItemStyle {
    Ordinary,
    Cfg,
    Signature,
    Macro,
}

fn spacing<'a>(gap: &'a str, left: &TokenType, right: &TokenType, style: ItemStyle) -> &'a str {
    use TokenType::*;
    // Whitespace before a dot is part of the call syntax. Likewise a stuck
    // operator must stay attached to the following token.
    if matches!(right, Dot | SpacedDot)
        || matches!(left, StuckOperator(_))
        || !gap.bytes().all(|b| matches!(b, b' ' | b'\t'))
    {
        return gap;
    }
    if style == ItemStyle::Cfg
        && (matches!(right, OpenParen | CloseParen | Coma) || matches!(left, OpenParen))
    {
        return "";
    }
    if style == ItemStyle::Macro {
        return if gap.is_empty() { "" } else { " " };
    }
    if !gap.is_empty()
        || matches!(
            left,
            Equal | Colon | Coma | Arrow | FatArrow | UnitArrow | CurriedArrow
        )
        || matches!(right, Equal | Arrow | FatArrow | UnitArrow | CurriedArrow)
        || (style == ItemStyle::Signature && matches!(right, Colon))
    {
        " "
    } else {
        ""
    }
}

/// Only compact a function when the entire header and the entire body each
/// occupy one line. Nested control flow must keep its significant indentation.
fn simple_body<'a>(source: &'a str, tokens: &[&Token]) -> Option<(usize, &'a str)> {
    let index = tokens
        .windows(2)
        .position(|pair| source[pair[0].span.end..pair[1].span.start].contains('\n'))?
        + 1;
    let arrow = tokens[index - 1];
    let last = tokens.last()?;
    let header = &source[tokens[0].span.start..arrow.span.end];
    let body = &source[tokens[index].span.start..last.span.end];
    let gap = &source[arrow.span.end..tokens[index].span.start];
    let lines = &gap[gap.find('\n')?..gap.rfind('\n')?];
    if !matches!(
        arrow.token_type,
        TokenType::Arrow | TokenType::CurriedArrow | TokenType::UnitArrow
    ) || header.contains('\n')
        || body.contains('\n')
        || !gap.lines().next()?.trim().is_empty()
        || !gap
            .lines()
            .all(|line| line.trim().is_empty() || line.trim_start().starts_with("//"))
        || (!lines.is_empty()
            && source[last.span.end..]
                .lines()
                .next()
                .is_some_and(|tail| !tail.trim().is_empty()))
    {
        return None;
    }
    Some((index, lines))
}
