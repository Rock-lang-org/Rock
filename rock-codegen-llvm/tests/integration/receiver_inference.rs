use std::sync::atomic::Ordering;

use crate::support::*;

#[test]
fn test_attached_postfix_call_applies_to_parenthesized_argument() {
    let output = compile_and_run(
        r#"
double = n -> n + n

main = !->
    n = double (Option::Some 21).unwrap_or 0
    n.println!
"#,
    );
    assert_eq!(output, "42\n");
}

#[test]
fn test_bind_callback_retries_outer_method_after_inner_method_resolves() {
    let output = compile_and_run(
        r#"
> std::io::fs::read_to_string

struct Turn
    < dir: I64

impl Turn
    new = letter ->
        Turn
            dir: if letter == 'R' then 1 else 0

parse = text ->
    mut turns = Vec::new!
    for item in text.split "\n"
        letter = item.char_at 0 .unwrap_or 'a'
        turns.push (Turn::new letter)
    Ok turns

load = -> read_to_string "" >>- parse

main = !->
    match load!
        Ok turns => turns.len!.println!
        Err _ => "read failed".println!
"#,
    );
    assert_eq!(output, "read failed\n");
}

const SHAPES: &str = r#"
struct Circle
    < r: I64

struct Square
    < s: I64

impl Circle
    @area: I64
    @area = -> self.r

impl Square
    @area: I64
    @area = -> self.s
"#;

fn compile_diagnostics(source: &str) -> Vec<rock_lib::diagnostic::Diagnostic> {
    let id = TEST_COUNTER.fetch_add(1, Ordering::SeqCst);
    let dir = test_temp_dir(id);
    std::fs::create_dir_all(&dir).unwrap();
    let entry = dir.join("test.rk");
    std::fs::write(&entry, source).unwrap();
    let result = rock_codegen_llvm::compile(&test_config(entry, dir.clone()));
    let _ = std::fs::remove_dir_all(&dir);
    result.expect_err("expected compilation to fail").0
}

fn compile_messages(source: &str) -> Vec<String> {
    compile_diagnostics(source)
        .into_iter()
        .map(|diagnostic| diagnostic.message)
        .collect()
}

/// The diagnostic whose message contains `message`.
fn find_diagnostic<'a>(
    diagnostics: &'a [rock_lib::diagnostic::Diagnostic],
    message: &str,
) -> &'a rock_lib::diagnostic::Diagnostic {
    diagnostics
        .iter()
        .find(|diagnostic| diagnostic.message.contains(message))
        .unwrap_or_else(|| {
            panic!(
                "expected a diagnostic containing {message:?}, got {:?}",
                diagnostics
                    .iter()
                    .map(|diagnostic| &diagnostic.message)
                    .collect::<Vec<_>>()
            )
        })
}

/// The secondary labels of `diagnostic`, each with the source text it spans.
fn spanned_labels(diagnostic: &rock_lib::diagnostic::Diagnostic) -> Vec<(String, String)> {
    let text = &diagnostic
        .source
        .as_ref()
        .expect("diagnostic carries its source")
        .text;
    diagnostic
        .secondary
        .iter()
        .map(|label| {
            (
                label.message.clone(),
                text[label.span.start..label.span.end].to_string(),
            )
        })
        .collect()
}

#[test]
fn test_caller_fixes_receiver_shared_by_two_impls() {
    let output = compile_and_run(&format!(
        "{SHAPES}
area_of = shape -> shape.area!

main = !->
    circle = Circle
        r: 3
    (area_of circle).println!
"
    ));
    assert_eq!(output, "3\n");
}

#[test]
fn test_caller_fixes_receiver_through_higher_order_call() {
    let output = compile_and_run(&format!(
        "{SHAPES}
area_of = shape -> shape.area!
apply = f, value -> f value

main = !->
    square = Square
        s: 4
    (apply area_of, square).println!
"
    ));
    assert_eq!(output, "4\n");
}

#[test]
fn test_unfixed_receiver_is_not_guessed_from_a_unique_method_name() {
    compile_should_fail(
        r#"
struct Circle
    < r: I64

impl Circle
    @area: I64
    @area = -> self.r

area_of = shape -> shape.area!

main = !-> ()
"#,
        "cannot infer the receiver type of 'area'",
    );
}

#[test]
fn test_receiver_used_with_two_types_is_reported() {
    let source = format!(
        "{SHAPES}
area_of = shape -> shape.area!

main = !->
    circle = Circle
        r: 3
    square = Square
        s: 4
    (area_of circle).println!
    (area_of square).println!
"
    );
    let diagnostics = compile_diagnostics(&source);
    let diagnostic = find_diagnostic(
        &diagnostics,
        "cannot infer the receiver type of 'area': callers supply conflicting types",
    );
    // Each conflicting call site is named, with the argument and its type.
    assert_eq!(
        spanned_labels(diagnostic),
        [
            (
                "called with `Circle` here".to_string(),
                "circle".to_string()
            ),
            (
                "called with `Square` here".to_string(),
                "square".to_string()
            ),
        ]
    );
}

#[test]
fn test_receiver_nested_in_conflicting_arguments_is_reported() {
    let source = format!(
        "{SHAPES}
area_of = option ->
    match option
        Option::Some shape => shape.area!
        Option::None => 0

main = !->
    circle = Circle
        r: 3
    square = Square
        s: 4
    (area_of (Option::Some circle)).println!
    (area_of (Option::Some square)).println!
"
    );
    let diagnostics = compile_diagnostics(&source);
    let diagnostic = find_diagnostic(
        &diagnostics,
        "cannot infer the receiver type of 'area': callers supply conflicting types",
    );
    // The receiver is only part of each argument, so the labels do not claim
    // the argument itself has that type.
    let labels = spanned_labels(diagnostic)
        .into_iter()
        .map(|(message, _)| message)
        .collect::<Vec<_>>();
    assert_eq!(
        labels,
        [
            "this argument supplies `Circle`",
            "this argument supplies `Square`"
        ]
    );
}

#[test]
fn test_receiver_returned_by_conflicting_closures_is_reported() {
    let source = format!(
        "{SHAPES}
area_of = make -> make!.area!

main = !->
    circle = Circle
        r: 3
    square = Square
        s: 4
    (area_of (-> circle)).println!
    (area_of (-> square)).println!
"
    );
    let diagnostics = compile_diagnostics(&source);
    let diagnostic = find_diagnostic(
        &diagnostics,
        "cannot infer the receiver type of 'area': callers supply conflicting types",
    );
    // The receiver is what each argument returns when called.
    let labels = spanned_labels(diagnostic)
        .into_iter()
        .map(|(message, _)| message)
        .collect::<Vec<_>>();
    assert_eq!(
        labels,
        [
            "this argument returns `Circle`",
            "this argument returns `Square`"
        ]
    );
}

#[test]
fn test_receiver_returned_by_conflicting_functions_is_reported() {
    let source = format!(
        "{SHAPES}
apply = f, x -> (f x).area!

circle_of: I64 -> Circle
circle_of = n -> Circle
    r: n

square_of: I64 -> Square
square_of = n -> Square
    s: n

main = !->
    (apply circle_of, 3).println!
    (apply square_of, 4).println!
"
    );
    let diagnostics = compile_diagnostics(&source);
    let diagnostic = find_diagnostic(
        &diagnostics,
        "cannot infer the receiver type of 'area': callers supply conflicting types",
    );
    assert_eq!(
        spanned_labels(diagnostic),
        [
            (
                "this argument returns `Circle`".to_string(),
                "circle_of".to_string()
            ),
            (
                "this argument returns `Square`".to_string(),
                "square_of".to_string()
            ),
        ]
    );
}

#[test]
fn test_closures_returning_one_type_fix_the_receiver() {
    // The closures capture different values, so their types differ, but both
    // return a Circle: the callers agree on the receiver.
    let output = compile_and_run(&format!(
        "{SHAPES}
area_of = make -> make!.area!

main = !->
    small = Circle
        r: 3
    large = Circle
        r: 4
    (area_of (-> small)).println!
    (area_of (-> large)).println!
"
    ));
    assert_eq!(output, "3\n4\n");
}

#[test]
fn test_single_caller_fixes_receiver_returned_by_its_callable() {
    let output = compile_and_run(&format!(
        "{SHAPES}
apply = f, x -> (f x).area!

circle_of: I64 -> Circle
circle_of = n -> Circle
    r: n

main = !->
    (apply circle_of, 3).println!
"
    ));
    assert_eq!(output, "3\n");
}

#[test]
fn test_callers_fix_receiver_through_a_called_local() {
    let output = compile_and_run(&format!(
        "{SHAPES}
area_of = make ->
    inner = make!
    inner!.area!

main = !->
    small = Circle
        r: 3
    large = Circle
        r: 5
    (area_of (-> (-> small))).println!
    (area_of (-> (-> large))).println!
"
    ));
    assert_eq!(output, "3\n5\n");
}

#[test]
fn test_callers_fix_receiver_through_chained_calls() {
    let output = compile_and_run(&format!(
        "{SHAPES}
area_of = make -> make!!.area!
area_of_grouped = make -> (make!)!.area!

main = !->
    small = Circle
        r: 3
    large = Circle
        r: 5
    (area_of (-> (-> small))).println!
    (area_of_grouped (-> (-> large))).println!
"
    ));
    assert_eq!(output, "3\n5\n");
}

#[test]
fn test_receiver_returned_through_chained_calls_is_reported() {
    let source = format!(
        "{SHAPES}
area_of = make -> make!!.area!

main = !->
    circle = Circle
        r: 3
    square = Square
        s: 4
    (area_of (-> (-> circle))).println!
    (area_of (-> (-> square))).println!
"
    );
    let diagnostics = compile_diagnostics(&source);
    let diagnostic = find_diagnostic(
        &diagnostics,
        "cannot infer the receiver type of 'area': callers supply conflicting types",
    );
    let labels = spanned_labels(diagnostic)
        .into_iter()
        .map(|(message, _)| message)
        .collect::<Vec<_>>();
    assert_eq!(
        labels,
        [
            "calling this argument twice returns `Circle`",
            "calling this argument twice returns `Square`"
        ]
    );
}

#[test]
fn test_receiver_returned_through_a_called_local_is_reported() {
    let source = format!(
        "{SHAPES}
area_of = make ->
    inner = make!
    inner!.area!

main = !->
    circle = Circle
        r: 3
    square = Square
        s: 4
    (area_of (-> (-> circle))).println!
    (area_of (-> (-> square))).println!
"
    );
    let diagnostics = compile_diagnostics(&source);
    let diagnostic = find_diagnostic(
        &diagnostics,
        "cannot infer the receiver type of 'area': callers supply conflicting types",
    );
    let labels = spanned_labels(diagnostic)
        .into_iter()
        .map(|(message, _)| message)
        .collect::<Vec<_>>();
    assert_eq!(
        labels,
        [
            "calling this argument twice returns `Circle`",
            "calling this argument twice returns `Square`"
        ]
    );
}

#[test]
fn test_conflicting_field_receiver_names_the_fixing_call() {
    let source = format!(
        "{SHAPES}
area_of = pair -> pair.0.area!

main = !->
    circle = Circle
        r: 3
    square = Square
        s: 4
    (area_of (circle, 1)).println!
    (area_of (square, 1)).println!
"
    );
    let diagnostics = compile_diagnostics(&source);
    let diagnostic = find_diagnostic(
        &diagnostics,
        "argument to 'area_of' does not match its inferred parameter type",
    );
    let text = &diagnostic.source.as_ref().unwrap().text;
    let primary = diagnostic.primary.as_ref().expect("primary label");
    assert!(
        text[primary.span.start..].starts_with("square"),
        "{:?}",
        &text[primary.span.start..primary.span.end]
    );
    // The call that fixed the parameter type is named too.
    let labels = spanned_labels(diagnostic);
    assert_eq!(labels.len(), 1, "{labels:?}");
    assert_eq!(
        labels[0].0,
        "parameter type `(Circle, I64)` comes from this call"
    );
    assert!(labels[0].1.starts_with("circle"), "{labels:?}");
}

#[test]
fn test_slice_of_caller_fixed_receiver_reduces_to_str() {
    let output = compile_and_run(
        r#"
tail_len = s -> (&s[1..]).len!

tail_number = s ->
    rest = &s[1..]
    rest.parse_i64!.unwrap_or 0

main = !->
    (tail_len (String::from "abc")).println!
    (tail_number (String::from "R42")).println!
"#,
    );
    assert_eq!(output, "2\n42\n");
}

#[test]
fn test_slice_of_caller_fixed_receiver_satisfies_trait_bounds() {
    let output = compile_and_run(
        r#"
parse = content ->
    mut out = Vec::new!
    for item in content.split "\n"
        rest = &item[1..]
        value = match rest.try_into!
            Ok n => n
            Err _ => 0
        out.push value
    out

main = !->
    (parse (String::from "R12\nL3")).println!
"#,
    );
    assert_eq!(output, "[12, 3]\n");
}

#[test]
fn test_bind_callback_returning_wrong_carrier_is_the_reported_cause() {
    let messages = compile_messages(
        r#"
> std::io::fs::read_to_string

parse = content ->
    mut out = Vec::new!
    for line in content.split "\n"
        out.push line
    out

load = -> read_to_string "input" >>- parse

main = !->
    for line in load!
        line.println!
"#,
    );
    assert_eq!(messages.len(), 1, "{messages:?}");
    assert!(
        messages[0].contains("does not implement trait `FnMut String, (Result _, IoError)`"),
        "{messages:?}"
    );
}
