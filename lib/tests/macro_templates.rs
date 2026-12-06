use rock_lib::{
    fmt::{format, FormatInput},
    macro_expansion::{expand_macros_with_context, MacroExpansionContext},
    parser::parse_string,
    Config,
};

fn assert_expands_to(input: &str, expected: &str) {
    let config = Config::default();
    let context = MacroExpansionContext::new(&config);
    let input = parse_string(input, &config).unwrap();
    let expanded = expand_macros_with_context(input, &context).unwrap();
    let expected = parse_string(expected, &config).unwrap();

    assert_eq!(
        format(FormatInput::program(&expanded)),
        format(FormatInput::program(&expected))
    );
}

#[test]
fn macro_template_keeps_declarations_after_blank_lines() {
    let declarations = r#"trait A
    @a: I64

trait B
    @b: I64

macro two
    $t:ty =>
        impl A for $t
            @a = -> 1

        impl B for $t
            @b = -> 2

"#;
    let main = "main = -> (5.a!, 5.b!)\n";
    assert_expands_to(
        &format!("{declarations}%two I64\n\n{main}"),
        &format!("{declarations}impl A for I64\n    @a = -> 1\n\nimpl B for I64\n    @b = -> 2\n\n{main}"),
    );
}

#[test]
fn macro_template_dereferences_captured_identifiers() {
    for (left, right) in [("*$x", "*$y"), ("* $x", "* $y")] {
        let declarations = format!(
            "macro deref_eq\n    $x:ident $y:ident =>\n        same = $x, $y -> {left} == {right}\n\n"
        );
        let main = "main = !->\n    a = 1\n    b = 1\n    (same &a, &b).println!\n";
        assert_expands_to(
            &format!("{declarations}%deref_eq left right\n\n{main}"),
            &format!("{declarations}same = left, right -> *left == *right\n\n{main}"),
        );
    }
}

#[test]
fn macro_template_keeps_spaced_infix_operators_and_sections() {
    let declarations = r#"macro multiply
    $x:ident =>
        product = n -> n * $x
        section = -> (* $x)

"#;
    assert_expands_to(
        &format!("{declarations}%multiply value\n"),
        &format!("{declarations}product = n -> n * value\nsection = -> (* value)\n"),
    );
}
