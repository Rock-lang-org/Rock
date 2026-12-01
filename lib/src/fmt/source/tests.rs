use std::path::Path;

use super::format_source;
use crate::Config;

fn fmt(source: &str) -> String {
    let config = Config::default();
    let once = format_source(Path::new("fmt.rk"), source, &config).unwrap();
    let twice = format_source(Path::new("fmt.rk"), &once, &config).unwrap();
    assert_eq!(once, twice, "formatting is not idempotent");
    once
}

#[test]
fn normalizes_spacing_and_collapses_single_line_bodies() {
    assert_eq!(fmt("main  =  ->\n    0\n"), "main = -> 0\n");
    assert_eq!(
        fmt("cfg (any(target_os=\"linux\" ,target_os=\"macos\"))\n    f = -> 1\n"),
        "cfg(any(target_os = \"linux\", target_os = \"macos\"))\n    f = -> 1\n"
    );
}

#[test]
fn keeps_significant_layout_of_nested_control_flow() {
    let source = "f = n ->\n    if n % 15 == 0 then 0\n    else if n % 3 == 0 then 1\n    else 3\n";
    assert_eq!(fmt(source), source);
    assert_eq!(
        fmt("g = ->\n    unsafe *((&fd) as *File)\n"),
        "g = -> unsafe *((&fd) as *File)\n"
    );
}

#[test]
fn keeps_exports_member_order_and_whitespace_sensitive_tokens() {
    let source = "< struct File\n    fd: I32\n\nimpl File\n    // closes\n    ~@close: I32\n    ~@close = -> 0\n\n    open: I32\n    open = -> 1\n\n< read = path ->\n    file.read (&mut buffer)\n    x = a.b!.c!\n";
    assert_eq!(fmt(source), source);
}

#[test]
fn moves_code_after_a_block_comment_to_its_own_line() {
    assert_eq!(
        fmt("/* doc */ main  =  ->  0\n"),
        "/* doc */\nmain = -> 0\n"
    );
}
