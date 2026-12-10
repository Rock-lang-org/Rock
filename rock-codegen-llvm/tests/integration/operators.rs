use crate::support::*;
use std::process::Command;
use std::sync::atomic::Ordering;

#[test]
fn test_stdlib_compound_assignment_operators() {
    let output = compile_and_run(
        r#"
main = !->
    mut value = 8 as I64
    value += 2 * 3
    value -= 2
    value *= 3
    value /= 2
    value %= 11
    value &= 6
    value |= 1
    value ^= 2
    value <<= 3
    value >>= 2
    value.println!
    mut small = 128 as U8
    small >>= 6
    small.println!
    mut float = 5.5 as F64
    float %= 2.0
    (float == 1.5).println!
    mut flag = true
    flag ^= true
    flag.println!
    mut doubled = 3 as I64
    increment = doubled
    doubled += increment
    doubled.println!
"#,
    );
    assert_eq!(output, "10\n2\ntrue\nfalse\n6\n");
}

#[test]
fn test_compact_borrow_of_negated_value() {
    let output = compile_and_run(
        r#"
show: &I64 -> ()
show = value !-> (*value).println!

main = !->
    value = 2 as I64
    show (&-value)
"#,
    );
    assert_eq!(output, "-2\n");
}

#[test]
fn test_indexed_compound_assignment_checks_only_the_index_method_it_calls() {
    let setup = r#"
struct Cell
    < value: I64

impl Index I64 for Cell
    type Output = I64
    unsafe @index = _ -> &@value

impl IndexMut I64 for Cell
    type Output = I64
    ^@index_mut = _ -> &mut @value

main = !->
    mut cell = Cell value: 1
"#;
    let output = compile_and_run(&format!("{setup}    cell[0] += 2\n    cell.value.println!\n"));
    assert_eq!(output, "3\n");
    compile_should_fail(
        &format!("{setup}    cell[0].println!\n"),
        "Call to unsafe function 'index' requires an unsafe block",
    );
}

#[test]
fn test_compound_assignment_coerces_literal_through_mutable_reference() {
    let output = compile_and_run(
        r#"
bump: &mut U8 -> ()
bump = value ->
    value += 1

main = !->
    mut value = 0 as U8
    bump (&mut value)
    value.println!
"#,
    );
    assert_eq!(output, "1\n");
}

#[test]
fn test_indexed_mutable_operator_preserves_mixed_type_literal() {
    let output = compile_and_run(
        r#"
infix 9 |+|
trait Update
    ^@|+|: I64 -> ()

impl Update for U8
    ^@|+| = rhs -> *self = rhs as U8

main = !->
    mut values = [0 as U8, 0 as U8]
    values[0] |+| 5
    values[0].println!
"#,
    );
    assert_eq!(output, "5\n");
}

#[test]
fn test_compound_assignment_inherits_mutable_receiver_borrow_rules() {
    compile_should_fail(
        "main = !->\n    mut value = 1 as I64\n    value += value\n",
        "borrow conflict",
    );
}

#[test]
fn test_compound_assignment_rejects_immutable_receiver() {
    compile_should_fail(
        "main = !->\n    value = 1 as I64\n    value += 2\n",
        "No implementation found for operator '+='",
    );
}

#[test]
fn test_compound_assignment_does_not_upgrade_explicit_shared_index_call() {
    compile_should_fail(
        r#"
main = !->
    mut values: Vec I64 = Vec::new!
    values.push 1
    *(values.index 0) += 2
"#,
        "No implementation found for operator '+='",
    );
}

#[test]
fn test_custom_mutable_operator_on_indexed_receiver() {
    let output = compile_and_run(
        r#"
infix 9 |+|
trait Update
    ^@|+|: I64 -> ()

impl Update for I64
    ^@|+| = rhs -> *self = (*self) + rhs

next: &mut I64 -> I64
next = calls ->
    *calls = (*calls) + 1
    0

main = !->
    mut calls = 0
    mut values = [10 as I64, 20 as I64]
    values[next (&mut calls)] |+| 5
    values[0].println!
    calls.println!
    mut vector: Vec I64 = Vec::new!
    vector.push 12
    vector[next (&mut calls)] |+| 3
    vector[0].println!
    calls.println!
    vector[next (&mut calls)] += 4
    vector[0].println!
    calls.println!
"#,
    );
    assert_eq!(output, "15\n1\n15\n2\n19\n3\n");
}

#[test]
fn test_numeric_literal_preserves_mixed_type_operator() {
    let output = compile_and_run(
        r#"
infix 9 |+|
trait Combine Rhs
    @|+|: Rhs -> I64

impl Combine I64 for U8
    @|+| = right -> right

main = !->
    left = 7 as U8
    (left |+| 42).println!
"#,
    );
    assert_eq!(output, "42\n");
}

#[test]
fn test_operator_declared_twice_is_rejected() {
    compile_should_fail(
        r#"
infix 9 |+|
|+| = a, b -> a + b
infix 9 |+|

main = !->
    (1 |+| 2).println!
"#,
        "Operator '|+|' is declared more than once",
    );
}

/// Writes `source` as crate `name` and publishes its artifact.
fn publish_operator_crate(
    dir: &std::path::Path,
    name: &str,
    source: &str,
    deps: Vec<(String, std::path::PathBuf)>,
) -> std::path::PathBuf {
    let entry = dir.join(format!("{name}.rk"));
    std::fs::write(&entry, source).unwrap();
    let artifact = dir.join(format!("{name}.rkca"));
    rock_codegen_llvm::compile_with_products(&rock_lib::Config {
        entry_file: entry,
        output_dir: dir.to_path_buf(),
        current_crate_name: Some(name.to_string()),
        extern_artifacts: deps,
        no_prelude: true,
        no_link: true,
        ..Default::default()
    })
    .unwrap()
    .products
    .unwrap()
    .write_artifact_to_path(&artifact)
    .unwrap();
    artifact
}

fn compile_operator_root(
    dir: &std::path::Path,
    deps: Vec<(String, std::path::PathBuf)>,
) -> Result<(), String> {
    let entry = dir.join("root.rk");
    std::fs::write(&entry, "main = -> 0\n").unwrap();
    rock_codegen_llvm::compile(&rock_lib::Config {
        entry_file: entry,
        output_dir: dir.to_path_buf(),
        extern_artifacts: deps,
        no_prelude: true,
        no_link: true,
        ..Default::default()
    })
    .map(|_| ())
    .map_err(|diagnostics| diagnostics.to_string())
}

#[test]
fn test_operator_declared_by_two_dependencies_is_rejected() {
    let dir = test_temp_dir(TEST_COUNTER.fetch_add(1, Ordering::SeqCst));
    std::fs::create_dir_all(&dir).unwrap();
    let _cleanup = TestDirCleanup(dir.clone());
    let left = publish_operator_crate(&dir, "left", "infix 9 |+|\n", Vec::new());
    let right = publish_operator_crate(&dir, "right", "infix 9 |+|\n", Vec::new());

    let error = compile_operator_root(
        &dir,
        vec![("left".to_string(), left), ("right".to_string(), right)],
    )
    .expect_err("two declarations of one operator must be rejected");

    assert!(
        error.contains("Operator '|+|' is declared more than once"),
        "{error}"
    );
}

#[test]
fn test_operator_inherited_through_two_dependencies_is_one_declaration() {
    let dir = test_temp_dir(TEST_COUNTER.fetch_add(1, Ordering::SeqCst));
    std::fs::create_dir_all(&dir).unwrap();
    let _cleanup = TestDirCleanup(dir.clone());
    let base = publish_operator_crate(&dir, "base", "infix 9 |+|\n", Vec::new());
    let middle = publish_operator_crate(
        &dir,
        "middle",
        "value = -> 1\n",
        vec![("base".to_string(), base.clone())],
    );

    compile_operator_root(
        &dir,
        vec![("base".to_string(), base), ("middle".to_string(), middle)],
    )
    .expect("an operator inherited through two paths is declared once");
}

#[test]
fn test_operator_declared_by_dependency_is_rejected() {
    compile_should_fail(
        r#"
infix 9 >>

main = !->
    1.println!
"#,
        "Operator '>>' is already declared by crate 'std'",
    );
}

#[test]
fn test_operator_resolution_does_not_depend_on_std_trait_names() {
    let output = compile_and_run(
        r#"< struct Boxed
    < value: I64

< trait Combine Rhs
    @+: Rhs -> I64

impl Combine Boxed for Boxed
    @+ = other -> self.value + other.value

main = ->
    lhs = Boxed
        value: 40
    rhs = Boxed
        value: 2
    result = lhs + rhs
    result.println!
    0
"#,
    );

    assert_eq!(output.trim(), "42");
}

#[test]
fn test_primitive_operator_semantics_come_from_user_defined_operator() {
    let output = compile_and_run(
        r#"+ = left, right -> ~I64Sub left, right

main = ->
    40 + 2 .println!
    0
"#,
    );

    assert_eq!(output.trim(), "38");
}

#[test]
fn test_primitive_operator_accepts_inferred_rhs_type() {
    let output = compile_and_run(
        r#"main = ->
    values = [2]
    result = 40 + values[0]
    result.println!
    0
"#,
    );

    assert_eq!(output.trim(), "42");
}

#[test]
fn test_logical_operators() {
    let output = compile_and_run(
        r#"
main = ->
    a = 5
    b = 10
    if a > 3 && b < 20
        1.println!
    else
        0.println!
    if a > 10 || b > 5
        1.println!
    else
        0.println!
    if a > 10 && b > 100
        1.println!
    else
        0.println!
    0
"#,
    );
    let lines: Vec<&str> = output.trim().lines().collect();
    assert_eq!(lines[0], "1"); // 5>3 && 10<20 = true
    assert_eq!(lines[1], "1"); // 5>10 || 10>5 = true
    assert_eq!(lines[2], "0"); // 5>10 && 10>100 = false
}

#[test]
fn test_logical_operators_short_circuit_rhs_bounds_checks() {
    let (output, success) = compile_and_run_with_status(
        r#"
main = ->
    arr = [1]
    if false && arr[1] == 0
        99.println!
    else
        1.println!
    if true || arr[1] == 0
        2.println!
    else
        99.println!
    0
"#,
    );

    assert!(
        success,
        "short-circuited RHS should not evaluate bounds checks"
    );
    let lines: Vec<&str> = output.trim().lines().collect();
    assert_eq!(lines, vec!["1", "2"]);
}

#[test]
fn test_std_pipe_operator_function() {
    let output = compile_and_run(
        r#"
inc = x -> x + 1

main = ->
    41 |> inc .println!
    (((Option::Some 41) <&> inc).unwrap_or 0) .println!
    0
"#,
    );

    let lines: Vec<&str> = output.trim().lines().collect();
    assert_eq!(lines, vec!["42", "42"]);
}

#[test]
fn test_module_local_pipe_operator_shadows_prelude() {
    let id = TEST_COUNTER.fetch_add(1, Ordering::SeqCst);
    let dir = test_temp_dir(id);
    std::fs::create_dir_all(&dir).unwrap();

    std::fs::write(
        dir.join("ops.rk"),
        "\
|> = x, f -> 43

< |>
",
    )
    .unwrap();

    std::fs::write(
        dir.join("test.rk"),
        "\
mod ops
> ops::|>

inc = x -> x + 1

main = ->
    41 |> inc .println!
    0
",
    )
    .unwrap();

    let config = test_config(dir.join("test.rk"), dir.clone());
    rock_codegen_llvm::compile(&config).expect("Compilation failed");

    let binary = dir.join("test");
    let output = Command::new(&binary)
        .output()
        .expect("Failed to run compiled binary");
    let stdout = String::from_utf8_lossy(&output.stdout).to_string();
    let _ = std::fs::remove_dir_all(&dir);

    assert_eq!(stdout.trim(), "43");
}

#[test]
fn test_root_pipe_operator_shadows_prelude_with_same_param_names() {
    let output = compile_and_run(
        r#"
|> = x, f -> 43
inc = x -> x + 1

main = ->
    41 |> inc .println!
    0
"#,
    );

    assert_eq!(output.trim(), "43");
}

/// Every std operator that makes sense is available on every primitive.
#[test]
fn test_std_operators_cover_all_primitives() {
    let mut source = String::from("main = !->\n");
    let mut expected = String::new();
    for ty in ["I8", "I16", "I32", "I64", "U8", "U16", "U32", "U64"] {
        source.push_str(&format!("    a{ty} = 6 as {ty}\n    b{ty} = 3 as {ty}\n"));
        for op in [
            "+", "-", "*", "/", "%", "&", "|", "^", "<<", ">>", "<", "<=", ">", ">=", "==", "!=",
        ] {
            source.push_str(&format!("    (a{ty} {op} b{ty}).println!\n"));
        }
        source.push_str(&format!("    (!a{ty}).println!\n"));
        expected
            .push_str("9\n3\n18\n2\n0\n2\n7\n5\n48\n0\nfalse\nfalse\ntrue\ntrue\nfalse\ntrue\n");
        expected.push_str(match ty {
            "U8" => "249\n",
            "U16" => "65529\n",
            "U32" => "4294967289\n",
            "U64" => "18446744073709551609\n",
            _ => "-7\n",
        });
    }
    for ty in ["F32", "F64"] {
        source.push_str(&format!(
            "    a{ty} = 6.0 as {ty}\n    b{ty} = 3.0 as {ty}\n"
        ));
        for op in ["+", "-", "*", "/", "%", "<", "<=", ">", ">=", "==", "!="] {
            source.push_str(&format!("    (a{ty} {op} b{ty}).println!\n"));
        }
        source.push_str(&format!("    (-a{ty}).println!\n"));
        expected.push_str("9\n3\n18\n2\n0\nfalse\nfalse\ntrue\ntrue\nfalse\ntrue\n-6\n");
    }
    for op in ["<", "<=", ">", ">=", "==", "!=", "&", "|", "^"] {
        source.push_str(&format!("    (true {op} false).println!\n"));
    }
    expected.push_str("false\nfalse\ntrue\ntrue\nfalse\ntrue\nfalse\ntrue\ntrue\n");
    for op in ["<", "<=", ">", ">=", "==", "!="] {
        source.push_str(&format!("    ('a' {op} 'b').println!\n"));
    }
    expected.push_str("true\ntrue\nfalse\nfalse\nfalse\ntrue\n");
    assert_eq!(compile_and_run(&source), expected);
}

/// An unsuffixed literal operand takes the other operand's primitive type.
#[test]
fn test_numeric_literal_operands_take_the_other_operand_type() {
    let mut source = String::from("main = !->\n");
    let mut expected = String::new();
    for ty in ["I8", "I16", "I32", "U8", "U16", "U32", "U64"] {
        source.push_str(&format!(
            "    x{ty}: {ty} = 5\n    x{ty}.println!\n    (x{ty} < 7).println!\n    (7 <= x{ty}).println!\n    (x{ty} + 7).println!\n    (7 - x{ty}).println!\n    (x{ty} == 5).println!\n    (x{ty} & 4).println!\n    (x{ty} << 1).println!\n"
        ));
        expected.push_str("5\ntrue\nfalse\n12\n2\ntrue\n4\n10\n");
    }
    source.push_str("    y: F32 = 1.5\n    (y < 2.0).println!\n    (y * 2.0).println!\n");
    expected.push_str("true\n3\n");
    assert_eq!(compile_and_run(&source), expected);
}

#[test]
fn test_out_of_range_literal_operand_is_rejected() {
    compile_should_fail(
        "main = !->\n    x = 5 as U8\n    (x < 300).println!\n",
        "integer literal 300 is out of range for `U8`",
    );
}

/// A user-defined operator and types, so these diagnostics do not depend on
/// which operator impls std ships.
const SCALE_OPERATOR_PRELUDE: &str = r#"
infix 7 |*|
trait Scale Rhs
    @|*|: Rhs -> Point

struct Point
    < x: I64

impl Copy for Point

impl Scale Point for Point
    @|*| = other -> other

struct Other
    < x: I64
"#;

fn single_operator_diagnostic(body: &str) -> rock_lib::diagnostic::Diagnostic {
    let id = TEST_COUNTER.fetch_add(1, Ordering::SeqCst);
    let dir = test_temp_dir(id);
    std::fs::create_dir_all(&dir).unwrap();
    let entry = dir.join("test.rk");
    std::fs::write(&entry, format!("{SCALE_OPERATOR_PRELUDE}\n{body}")).unwrap();
    let result = rock_codegen_llvm::compile(&test_config(entry, dir.clone()));
    let _ = std::fs::remove_dir_all(&dir);
    let diagnostics = result.expect_err("expected compilation to fail").0;
    let messages = diagnostics
        .iter()
        .map(|diagnostic| diagnostic.message.as_str())
        .collect::<Vec<_>>();
    assert_eq!(
        diagnostics.len(),
        1,
        "expected one diagnostic, got {messages:?}"
    );
    diagnostics.into_iter().next().unwrap()
}

#[test]
fn test_operator_error_shows_both_operands_and_derefs_right_reference() {
    let diagnostic = single_operator_diagnostic(
        "main = ->\n    p = Point\n        x: 2\n    r = &p\n    s = p |*| r\n",
    );
    assert_eq!(
        diagnostic.message,
        "No implementation found for operator '|*|' for `Point |*| &Point`"
    );
    assert_eq!(diagnostic.help, vec!["dereference `r` with `*r`"]);
    let primary = diagnostic.primary.expect("primary label");
    assert_eq!(primary.span.end - primary.span.start, 1, "label on `r`");
}

#[test]
fn test_operator_on_left_reference_selects_through_receiver_deref() {
    compile_should_pass(&format!(
        "{SCALE_OPERATOR_PRELUDE}\nmain = ->\n    p = Point\n        x: 2\n    r = &p\n    s = r |*| p\n"
    ));
}

#[test]
fn test_operator_error_on_two_references_derefs_right_operand() {
    let diagnostic = single_operator_diagnostic(
        "main = ->\n    p = Point\n        x: 2\n    a = &p\n    b = &p\n    s = a |*| b\n",
    );
    assert_eq!(
        diagnostic.message,
        "No implementation found for operator '|*|' for `&Point |*| &Point`"
    );
    assert_eq!(diagnostic.help, vec!["dereference `b` with `*b`"]);
}

#[test]
fn test_operator_error_derefs_nested_reference() {
    let diagnostic = single_operator_diagnostic(
        "main = ->\n    p = Point\n        x: 2\n    r = &p\n    rr = &r\n    s = p |*| rr\n",
    );
    assert_eq!(
        diagnostic.message,
        "No implementation found for operator '|*|' for `Point |*| &&Point`"
    );
    assert_eq!(diagnostic.help, vec!["dereference `rr` with `**rr`"]);
}

#[test]
fn test_operator_error_has_no_follow_on_error_for_failed_operand() {
    let diagnostic = single_operator_diagnostic(
        "main = ->\n    p = Point\n        x: 2\n    r = &p\n    s = p |*| r |*| r\n",
    );
    assert_eq!(
        diagnostic.message,
        "No implementation found for operator '|*|' for `Point |*| &Point`"
    );
}

#[test]
fn test_operator_error_without_any_impl_has_no_deref_help() {
    let diagnostic = single_operator_diagnostic(
        "main = ->\n    o = Other\n        x: 1\n    q = &o\n    s = q |*| q\n",
    );
    assert_eq!(
        diagnostic.message,
        "No implementation found for operator '|*|' for `&Other |*| &Other`"
    );
    assert!(diagnostic.help.is_empty(), "{:?}", diagnostic.help);
}

#[test]
fn test_arithmetic_on_match_bindings_borrowed_from_receiver() {
    let output = compile_and_run(
        r#"
enum Shape
    Circle I64
    Rect I64, I64

impl Shape
    @area = ->
        match @
            Shape::Circle r => 3 * r * r
            Shape::Rect w, h => w * h

main = ->
    Shape::Rect 3, 4
        |> (.area!)
        |> (.println!)
    Shape::Circle 2
        |> (.area!)
        |> (.println!)
"#,
    );
    assert_eq!(output, "12\n12\n");
}

#[test]
fn test_arithmetic_with_reference_operands() {
    let output = compile_and_run(
        r#"
main = ->
    a = 3
    b = 4
    r = &a
    h = &b
    (2 * r).println!
    (r * 2).println!
    (r * h).println!
    (r - h).println!
    (h + r).println!
    (h / r).println!
    (h % r).println!
    f = 2.5
    g = &f
    (2.0 * g).println!
    (g * g).println!
    (g - 0.5).println!
"#,
    );
    assert_eq!(output, "6\n6\n12\n-1\n7\n1\n1\n5\n6.25\n2\n");
}

#[test]
fn test_value_arithmetic_still_infers_unannotated_literals() {
    let output = compile_and_run(
        r#"
add = a, b -> a + b

main = ->
    x = 3
    y = x * 2
    y.println!
    (6 * 7).println!
    a = 5
    b = 7
    (a + b).println!
    (add 1, 2).println!
    i = 0
    total = 0
    while i < 5
        total = total + i
        i = i + 1
    total.println!
    small = (3 as I32) * 4
    small.println!
    byte = (200 as U8) + 50
    byte.println!
    (0.5 * 4.0).println!
"#,
    );
    assert_eq!(output, "6\n42\n12\n3\n10\n12\n250\n2\n");
}

#[test]
fn test_generic_arithmetic_bounds_still_select_value_impls() {
    let output = compile_and_run(
        r#"
square: T -> T::Output where T: Mul T, T: Copy
square = x -> x * x

sum: T -> T -> T::Output where T: Add T
sum = a, b -> a + b

main = ->
    (square 7).println!
    (square 1.5).println!
    (sum 2, 3).println!
"#,
    );
    assert_eq!(output, "49\n2.25\n5\n");
}

#[test]
fn test_compound_assignment_with_reference_right_operand() {
    let output = compile_and_run(
        r#"
main = ->
    a = 3
    r = &a
    mut m = 10
    m += r
    m.println!
    m -= r
    m.println!
    m *= r
    m.println!
    m /= r
    m.println!
    m %= r
    m.println!
    mut f = 1.5
    g = 2.0
    f *= &g
    f.println!
"#,
    );
    assert_eq!(output, "13\n10\n30\n10\n1\n3\n");
}
