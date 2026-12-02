use rock_lib::Span;
use tower_lsp::lsp_types::{Position, Range};

pub(crate) fn span_range(span: &Span, text: &str) -> Range {
    Range::new(position_at(text, span.start), position_at(text, span.end))
}

pub(crate) fn byte_offset(text: &str, position: Position) -> Option<usize> {
    let mut line = 0_u32;
    let mut line_start = 0;
    for (index, ch) in text.char_indices() {
        if line == position.line {
            line_start = index;
            break;
        }
        if ch == '\n' {
            line += 1;
            line_start = index + 1;
        }
    }
    if line != position.line {
        if position.line == line && line_start == text.len() {
            return Some(text.len());
        }
        return None;
    }

    let mut utf16_column = 0_u32;
    for (relative, ch) in text[line_start..].char_indices() {
        if ch == '\n' || utf16_column >= position.character {
            return Some(line_start + relative);
        }
        utf16_column += ch.len_utf16() as u32;
        if utf16_column > position.character {
            return Some(line_start + relative);
        }
    }
    (utf16_column <= position.character).then_some(text.len())
}

pub(crate) fn position_at(text: &str, offset: usize) -> Position {
    let offset = offset.min(text.len());
    let offset = (0..=offset)
        .rev()
        .find(|index| text.is_char_boundary(*index))
        .unwrap_or(0);
    let prefix = &text[..offset];
    let line = prefix.bytes().filter(|byte| *byte == b'\n').count() as u32;
    let line_start = prefix.rfind('\n').map_or(0, |index| index + 1);
    let character = prefix[line_start..].encode_utf16().count() as u32;
    Position::new(line, character)
}
