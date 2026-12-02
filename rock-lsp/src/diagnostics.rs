use std::path::Path;

use rock_lib::analysis::Analysis;
use rock_lib::diagnostic::{
    Diagnostic as RockDiagnostic, DiagnosticLocation, DiagnosticSeverity as RockSeverity,
};
use tower_lsp::lsp_types::{
    Diagnostic, DiagnosticRelatedInformation, DiagnosticSeverity, InlayHint, InlayHintKind,
    InlayHintLabel, Location, NumberOrString, Position, Range, Url,
};

use crate::position::{byte_offset, position_at, span_range};

pub(crate) fn diagnostic_to_lsp(
    diagnostic: &RockDiagnostic,
    uri: &Url,
    text: &str,
) -> Option<Diagnostic> {
    let path = uri.to_file_path().ok()?;
    match &diagnostic.location {
        DiagnosticLocation::Project(project) if !path.starts_with(project) => return None,
        DiagnosticLocation::File(file) | DiagnosticLocation::Artifact(file) if file != &path => {
            return None;
        }
        _ => {}
    }
    let span =
        diagnostic
            .primary
            .as_ref()
            .map(|label| &label.span)
            .or(match &diagnostic.location {
                DiagnosticLocation::Source(span) => Some(span),
                _ => None,
            });
    if span.is_some_and(|span| span.file_path != path) {
        return None;
    }

    let mut message = diagnostic.message.clone();
    if let Some(primary) = &diagnostic.primary {
        if !primary.message.is_empty() && primary.message != diagnostic.message {
            message.push('\n');
            message.push_str(&primary.message);
        }
    }
    for note in &diagnostic.notes {
        message.push_str("\nnote: ");
        message.push_str(note);
    }
    for help in &diagnostic.help {
        message.push_str("\nhelp: ");
        message.push_str(help);
    }

    let related_information = diagnostic
        .secondary
        .iter()
        .filter_map(|label| {
            let (related_uri, related_text) = if label.span.file_path == path {
                (uri.clone(), text)
            } else {
                let source = diagnostic.source.as_ref()?;
                let related_text = source
                    .related
                    .get(label.span.file_path.as_path())
                    .map(|related| related.text.as_str())
                    .or_else(|| {
                        (source.display_path == label.span.file_path)
                            .then_some(source.text.as_str())
                    })?;
                (
                    Url::from_file_path(&label.span.file_path).ok()?,
                    related_text,
                )
            };
            Some(DiagnosticRelatedInformation {
                location: Location::new(related_uri, span_range(&label.span, related_text)),
                message: label.message.clone(),
            })
        })
        .collect::<Vec<_>>();

    Some(Diagnostic {
        range: span
            .map(|span| span_range(span, text))
            .unwrap_or_else(|| Range::new(Position::new(0, 0), Position::new(0, 0))),
        severity: Some(match diagnostic.severity {
            RockSeverity::Error => DiagnosticSeverity::ERROR,
            RockSeverity::Warning => DiagnosticSeverity::WARNING,
            RockSeverity::Info => DiagnosticSeverity::INFORMATION,
            RockSeverity::Hint => DiagnosticSeverity::HINT,
        }),
        code: diagnostic
            .code
            .map(|code| NumberOrString::String(code.as_str().to_string())),
        code_description: None,
        source: Some("rock".to_string()),
        message,
        related_information: (!related_information.is_empty()).then_some(related_information),
        tags: None,
        data: None,
    })
}

pub(crate) fn type_hints_to_lsp(
    analysis: &Analysis,
    path: &Path,
    text: &str,
    range: Range,
) -> Vec<InlayHint> {
    let (Some(start), Some(end)) = (byte_offset(text, range.start), byte_offset(text, range.end))
    else {
        return Vec::new();
    };
    analysis
        .type_hints(path, start..end)
        .into_iter()
        .map(|hint| InlayHint {
            position: position_at(text, hint.offset),
            label: InlayHintLabel::String(format!(": {}", hint.ty)),
            kind: Some(InlayHintKind::TYPE),
            text_edits: None,
            tooltip: None,
            padding_left: None,
            padding_right: None,
            data: None,
        })
        .collect()
}
