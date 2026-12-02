use std::path::PathBuf;

/// Parse a `name=path` CLI argument, rejecting missing `=` or empty sides.
pub fn parse_name_path(value: &str) -> Result<(String, PathBuf), &'static str> {
    let (name, path) = value.split_once('=').ok_or("expected name=path")?;
    if name.is_empty() || path.is_empty() {
        return Err("expected non-empty name=path");
    }
    Ok((name.to_string(), PathBuf::from(path)))
}

/// Collect `-A`/`-W`/`-D` lint flag occurrences in command-line order.
///
/// `specs` maps each argument ID (e.g. `"allow"`, `"warn"`, `"deny"`) to the
/// caller's representation (`"-A"` or `LintLevel::Allow`), and `fetch` returns
/// the `(position_index, lint_name)` pairs recorded for that ID.
pub fn ordered_lint_entries<T: Copy, I>(
    specs: &[(&str, T)],
    mut fetch: impl FnMut(&str) -> I,
) -> Vec<(T, String)>
where
    I: IntoIterator<Item = (usize, String)>,
{
    let mut ordered = Vec::new();
    for &(id, tag) in specs {
        for (index, name) in fetch(id) {
            ordered.push((index, tag, name));
        }
    }
    ordered.sort_by_key(|(index, _, _)| *index);
    ordered
        .into_iter()
        .map(|(_, tag, name)| (tag, name))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_name_path_accepts_valid_pair_and_rejects_malformed_inputs() {
        assert_eq!(
            parse_name_path("std=build/std.rkca"),
            Ok(("std".to_string(), PathBuf::from("build/std.rkca")))
        );
        assert_eq!(
            parse_name_path("dep=a=b/dep.rkca"),
            Ok(("dep".to_string(), PathBuf::from("a=b/dep.rkca")))
        );
        assert!(parse_name_path("std").is_err());
        assert!(parse_name_path("=build/std.rkca").is_err());
        assert!(parse_name_path("std=").is_err());
    }

    #[test]
    fn ordered_lint_entries_sorts_by_command_line_index() {
        let specs = [("allow", "-A"), ("warn", "-W"), ("deny", "-D")];
        let ordered = ordered_lint_entries(&specs, |id| match id {
            "allow" => vec![(3, "dead_code".to_string())],
            "warn" => vec![(1, "unused_variables".to_string()), (5, "all".to_string())],
            "deny" => vec![(2, "unused_imports".to_string())],
            _ => Vec::new(),
        });
        assert_eq!(
            ordered,
            vec![
                ("-W", "unused_variables".to_string()),
                ("-D", "unused_imports".to_string()),
                ("-A", "dead_code".to_string()),
                ("-W", "all".to_string()),
            ]
        );
    }
}
