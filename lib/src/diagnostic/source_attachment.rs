use super::*;

impl DiagnosticSourceMap {
    pub fn source_for_path(&self, path: &Path) -> Option<&DiagnosticSource> {
        self.by_path.get(path)
    }

    pub(crate) fn insert_source(&mut self, paths: [&Path; 3], source: DiagnosticSource) {
        for path in paths {
            self.by_path.insert(path.to_path_buf(), source.clone());
        }
    }

    pub fn attach(&self, diagnostic: &mut Diagnostic) {
        let DiagnosticLocation::Source(primary_span) = &diagnostic.location else {
            return;
        };
        let source = diagnostic
            .source
            .clone()
            .or_else(|| self.source_for_path(&primary_span.file_path).cloned());
        if let Some(mut source) = source {
            for label in diagnostic.primary.iter().chain(diagnostic.secondary.iter()) {
                let span = &label.span;
                if span.file_path != primary_span.file_path {
                    if let Some(related) = self.source_for_path(&span.file_path) {
                        source.related.insert(
                            span.file_path.to_path_buf(),
                            DiagnosticRelatedSource {
                                display_path: related.display_path.clone(),
                                text: related.text.clone(),
                            },
                        );
                    }
                }
            }
            diagnostic.source = Some(source);
            if diagnostic.primary.is_none() {
                diagnostic.primary = Some(DiagnosticLabel::new(
                    diagnostic.message.clone(),
                    primary_span.clone(),
                ));
            }
        }
    }
}
