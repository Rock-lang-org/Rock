use std::{fmt, fmt::Write, path::Path};

use super::{FormatContext, FormatNode, FormatTrivia};
use crate::{
    lexer::Lexer,
    parser::{self, CfgPredicate, ParseCtx, ParseError, SourceItem, SourceItemKind},
    Config,
};

/// Format the original module syntax, before target selection removes cfg branches.
pub fn format_source(path: &Path, source: &str, config: &Config) -> Result<String, ParseError> {
    let tokens = Lexer::new(path.to_owned(), source)
        .and_then(|mut lexer| lexer.collect())
        .map_err(ParseError::Lexer)?;
    parser::reset_best_error();
    let (_, items) =
        parser::file_items(ParseCtx::from(&tokens, config)).map_err(parser::get_best_error)?;
    let mut offsets = Vec::new();
    let mut lines = Vec::new();
    render(&items, &mut FormatContext::new(), &mut offsets, &mut lines)
        .expect("formatting into a String should not fail");
    let trivia = FormatTrivia::from_item_offsets(source, &offsets);
    let mut output = String::new();
    for (index, item) in lines.iter().enumerate() {
        trivia.write_leading(index, &mut output);
        output.push_str(&trivia.apply_to_item(index, item));
    }
    trivia.write_module_trailing(&mut output);
    Ok(output)
}

fn render(
    items: &[SourceItem],
    context: &mut FormatContext,
    offsets: &mut Vec<usize>,
    lines: &mut Vec<String>,
) -> fmt::Result {
    for item in items {
        offsets.push(item.span.start);
        let mut text = String::new();
        context.write_indent(&mut text)?;
        match &item.kind {
            SourceItemKind::Decl(decl) => {
                decl.fmt_with(context, &mut text)?;
                lines.push(text);
            }
            SourceItemKind::Cfg(predicate, body) => {
                writeln!(text, "cfg({predicate})")?;
                lines.push(text);
                context.increase_indent();
                render(body, context, offsets, lines)?;
                context.decrease_indent();
            }
        }
    }
    Ok(())
}

impl fmt::Display for CfgPredicate {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Pair { key, value } => write!(f, "{key} = \"{value}\""),
            Self::Not(item) => write!(f, "not({item})"),
            Self::All(items) | Self::Any(items) => {
                let name = if matches!(self, Self::All(_)) {
                    "all"
                } else {
                    "any"
                };
                write!(f, "{name}(")?;
                for (i, item) in items.iter().enumerate() {
                    if i != 0 {
                        f.write_str(", ")?;
                    }
                    write!(f, "{item}")?;
                }
                f.write_str(")")
            }
        }
    }
}
