use crate::support::*;

#[test]
fn test_std_into_uses_from_blanket_impl() {
    let output = compile_and_run(
        r#"
struct Small
    < value: I64

struct Big
    < value: I64

impl From Small for Big
    from = small ->
        Big
            value: small.value + 1

main = ->
    small = Small
        value: 41
    big: Big = small.into!
    big.value.println!
    0
"#,
    );
    assert_eq!(output.trim(), "42");
}

#[test]
fn test_static_trait_overloads_infer_arguments_without_std() {
    let status = compile_and_run_without_std(
        r#"
trait Convert T
    convert: T -> Self

struct Value
    < value: I64

impl Convert I64 for Value
    convert = input -> Value
        value: input

impl Convert Bool for Value
    convert = input -> Value
        value: if input
            42
        else
            0

main = ->
    convert_integer: I64 -> Value = Value::convert
    integer = convert_integer 7
    boolean = Value::convert true
    ~I64Add integer.value, boolean.value
"#,
    );
    assert_eq!(status, 49);
}

#[test]
fn test_std_string_from_conversions() {
    let output = compile_and_run(
        r#"
convert: T -> U where U: From T
convert = value -> U::from value

main = !->
    text = String::from "hello"
    text.println!
    text.len!.println!
    42.show!.println!
    (-7).show!.println!
    0.show!.println!
    String::from 3.5 .println!
    String::from 'R' .println!
    String::from "" .len!.println!
    bytes = [82 as U8, 111 as U8, 99 as U8, 107 as U8]
    String::from (&bytes) .println!
    generic_text: String = convert "generic"
    generic_number: String = convert 3.5
    generic_text.println!
    generic_number.println!
    converted: String = 'R'.into!
    converted.println!
    owned = String::from text
    owned.println!
"#,
    );
    assert_eq!(
        output,
        "hello\n5\n42\n-7\n0\n3.5\nR\n0\nRock\ngeneric\n3.5\nR\nhello\n"
    );
}

#[test]
fn test_std_string_from_rejects_unsupported_source() {
    compile_should_fail(
        r#"
main = !->
    String::from true .println!
"#,
        "does not implement trait",
    );
}

#[test]
fn test_std_string_from_integer_sources() {
    let output = compile_and_run(
        r#"
convert: T -> U where U: From T
convert = value -> U::from value

main = !->
    String::from 0 .println!
    String::from 42 .println!
    String::from (-7) .println!
    String::from (-9223372036854775807 - 1) .println!
    String::from 9223372036854775807 .println!
    String::from (0 as U64) .println!
    String::from (42 as U64) .println!
    String::from ((-1) as U64) .println!
    signed: String = (-7).into!
    unsigned: String = ((-1) as U64).into!
    signed.println!
    unsigned.println!
    generic_signed: String = convert 42
    generic_unsigned: String = convert (42 as U64)
    generic_signed.println!
    generic_unsigned.println!
"#,
    );
    assert_eq!(
        output,
        "0\n42\n-7\n-9223372036854775808\n9223372036854775807\n0\n42\n18446744073709551615\n-7\n18446744073709551615\n42\n42\n"
    );
}

#[test]
fn test_std_into_on_signatureless_parameter_binds_target_from_annotation() {
    let output = compile_and_run(
        r#"
show = value !->
    text: String = value.into!
    text.println!

main = !->
    show "hi"
"#,
    );
    assert_eq!(output, "hi\n");
}

#[test]
fn test_concrete_subject_where_clause_is_assumed_in_body_and_specialized_per_call() {
    let output = compile_and_run(
        r#"
show: T -> () where String: From T, T: Copy
show = value !->
    text = String::from value
    text.println!
    again: String = value.into!
    again.println!

main = !->
    show "hi"
    show 'c'
"#,
    );
    assert_eq!(output, "hi\nhi\nc\nc\n");
}

#[test]
fn test_concrete_subject_where_clause_is_checked_at_call_sites() {
    compile_should_fail(
        r#"
show: T -> () where String: From T, T: Copy
show = value !-> ()

struct Opaque

main = !->
    show Opaque
"#,
        "does not implement trait `From Opaque` (required by call to generic function 'show')",
    );
}

#[test]
fn test_uncalled_signatureless_static_from_generalizes_to_where_clause() {
    let output = compile_and_run(
        r#"
show = value !->
    text = String::from value
    text.println!

main = !->
    "ok".println!
"#,
    );
    assert_eq!(output, "ok\n");
}

#[test]
fn test_static_from_with_unabstractable_free_argument_still_fails() {
    compile_should_fail(
        r#"
main = !->
    text = String::from (Vec::new!)
    ()
"#,
        "does not implement trait",
    );
}

#[test]
fn test_std_fixed_u8_arrays_convert_to_string_for_any_length() {
    let output = compile_and_run(
        r#"
main = ->
    short = [82 as U8, 111 as U8, 99 as U8, 107 as U8]
    short_string: String = String::from (&short)
    short_string.println!

    long = [72 as U8, 101 as U8, 108 as U8, 108 as U8, 111 as U8, 44 as U8, 32 as U8, 82 as U8, 111 as U8, 99 as U8, 107 as U8]
    long_string: String = String::from (&long)
    long_string.println!

    from_bytes = [70 as U8, 114 as U8, 111 as U8, 109 as U8]
    from_string: String = String::from (&from_bytes)
    from_string.println!

    empty: [U8; 0] = []
    empty_string: String = String::from (&empty)
    empty_string.len!.println!
    0
"#,
    );

    assert_eq!(output, "Rock\nHello, Rock\nFrom\n0\n");
}

#[test]
fn test_array_print() {
    let output = compile_and_run(
        r#"
main = ->
    // Test 1: Simple integer array
    arr = [1, 2, 3, 4, 5]
    arr.println!

    // Test 2: Array with different values
    numbers = [10, 20, 30]
    numbers.println!

    // Test 3: Empty array
    empty: [I64; 0] = []
    empty.println!

    // Test 4: Single element
    single = [42]
    single.println!

    0
"#,
    );
    let lines: Vec<&str> = output.trim().lines().collect();
    assert_eq!(lines[0], "[1, 2, 3, 4, 5]");
    assert_eq!(lines[1], "[10, 20, 30]");
    assert_eq!(lines[2], "[]");
    assert_eq!(lines[3], "[42]");
}

#[test]
fn test_int_to_string() {
    let output = compile_and_run(
        r#"
main = ->
    s = int_to_string 42
    s.println!
    num_str = int_to_string 100
    result = (String::from "Value: ").concat (num_str.clone!)
    result.println!
    0
"#,
    );
    let lines: Vec<&str> = output.trim().lines().collect();
    assert_eq!(lines[0], "42");
    assert_eq!(lines[1], "Value: 100");
}

#[test]
fn test_std_conversions_return_owned_strings() {
    let (output, success) = compile_and_run_with_status(
        r#"
main = ->
    i = int_to_string 12345
    i.println!
    i.len!.println!

    neg = int_to_string (-7)
    neg.println!
    neg.len!.println!

    f = float_to_string 3.5
    f.println!
    f.len! > 0 .println!

    string_to_int "42" .println!
    string_to_float "2.5" .println!
    0
"#,
    );
    assert!(success, "program failed with stdout: {output:?}");
    let lines: Vec<&str> = output.trim().lines().collect();
    assert_eq!(lines[0], "12345");
    assert_eq!(lines[1], "5");
    assert_eq!(lines[2], "-7");
    assert_eq!(lines[3], "2");
    assert_eq!(lines[4], "3.5");
    assert_eq!(lines[5], "true");
    assert_eq!(lines[6], "42");
    assert_eq!(lines[7], "2.5");
}

#[test]
fn test_std_string_helpers_return_owned_values() {
    let (output, success) = compile_and_run_with_status(
        r#"
main = ->
    joined: String = string_concat "Rock", "Lang"
    joined.println!
    joined.len!.println!

    upper: String = joined.to_uppercase!
    upper.println!
    pieces: Vec String = "R,o".split ","
    pieces.len!.println!
    0
"#,
    );
    assert!(success, "program failed with stdout: {output:?}");
    let lines: Vec<&str> = output.trim().lines().collect();
    assert_eq!(lines, vec!["RockLang", "8", "ROCKLANG", "2"]);
}

#[test]
fn test_std_string_add_operators() {
    let src = r#"
main = ->
    suffix = String::from "!"
    prefix = "Hello, " + "Rock"
    a = prefix + " language"
    b = "Greeting: " + a
    c = b + suffix
    c.println!
    0
"#;

    let output = compile_and_run(src);
    assert_eq!(output, "Greeting: Hello, Rock language!\n");
}

#[test]
fn test_std_repeated_primitive_show_println_drops_temporaries() {
    let (output, success) = compile_and_run_with_status(
        r#"
main = ->
    i = 0
    while i < 5
        (100 + i).println!
        (i as F64).println!
        true.println!
        'x'.println!
        i = i + 1
    0
"#,
    );
    assert!(success, "program failed with stdout: {output:?}");
    let lines: Vec<&str> = output.trim().lines().collect();
    assert_eq!(lines.len(), 20);
    assert_eq!(lines[0], "100");
    assert_eq!(lines[1], "0");
    assert_eq!(lines[2], "true");
    assert_eq!(lines[3], "x");
    assert_eq!(lines[16], "104");
    assert_eq!(lines[18], "true");
    assert_eq!(lines[19], "x");
}

#[test]
fn test_into_on_str_reference_receiver_converts_to_string() {
    let output = compile_and_run(
        r#"
pick: Bool -> String
pick = flag ->
    if flag
        "yes".into!
    else
        String::from "no"

main = !->
    s: String = "x".into!
    s.println!
    t: String = match 1
        1 => "one".into!
        _ => String::from "other"
    t.println!
    (pick true).println!
    (pick false).println!
"#,
    );
    assert_eq!(output, "x\none\nyes\nno\n");
}

#[test]
fn test_into_on_reference_receiver_uses_user_from_impl() {
    let output = compile_and_run(
        r#"
struct W
    < v: I64

impl From &Str for W
    from = s -> W
        v: s.len!

struct Meters
    < v: I64

struct Label
    < v: I64

impl From &Meters for Label
    from = m -> Label
        v: m.v + 1

main = !->
    w: W = "abc".into!
    w.v.println!
    m = Meters
        v: 9
    l: Label = (&m).into!
    l.v.println!
"#,
    );
    assert_eq!(output, "3\n10\n");
}

#[test]
fn test_into_by_value_conversions_still_work() {
    let output = compile_and_run(
        r#"
struct W
    < v: I64

impl From I64 for W
    from = n -> W
        v: n

main = !->
    c: String = 'c'.into!
    c.println!
    f: F64 = 1.5.into!
    f.println!
    w: W = 7.into!
    w.v.println!
    values: Vec I64 = [1, 2, 3].into!
    values.len!.println!
"#,
    );
    assert_eq!(output, "c\n1.5\n7\n3\n");
}

#[test]
fn test_borrowed_callables_satisfy_functor_and_monad_operators() {
    let output = compile_and_run(
        r#"
infix 9 >|
>| = a, f -> a <&> (>>- &f)

options = ->
    mut values: Vec (Option I64) = Vec::new!
    values.push (Some 1)
    values.push (Some 3)
    values

main = !->
    step = x -> Some (x + 1)
    (options! <&> (>>- &step)).println!
    mut counted = x -> Some (x * 10)
    (options! <&> (>>- &mut counted)).println!
    (options! >| (x -> Some (x - 1))).println!
"#,
    );

    assert_eq!(
        output,
        "[Some(2), Some(4)]\n[Some(10), Some(30)]\n[Some(0), Some(2)]\n"
    );
}

#[test]
fn test_closure_moving_a_captured_callable_is_not_fn_mut() {
    compile_should_fail(
        r#"
main = !->
    mut values: Vec (Option I64) = Vec::new!
    values.push (Some 1)
    values.push (Some 3)
    step = x -> Some (x + 1)
    (values <&> (>>- step)).println!
"#,
        "does not implement trait `FnMut",
    );
}

#[test]
fn test_operator_bound_failure_points_at_its_operand() {
    let source = r#"
main = !->
    mut values: Vec (Option I64) = Vec::new!
    values.push (Some 1)
    step = x -> Some (x + 1)
    (values <&> (>>- step)).println!
"#;
    let id = TEST_COUNTER.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
    let dir = test_temp_dir(id);
    std::fs::create_dir_all(&dir).unwrap();
    let source_path = dir.join("test.rk");
    std::fs::write(&source_path, source).unwrap();
    let diagnostics = rock_codegen_llvm::compile(&test_config(source_path, dir.clone()))
        .expect_err("expected compilation to fail");
    let diagnostic = diagnostics
        .0
        .iter()
        .find(|diagnostic| {
            diagnostic
                .message
                .contains("does not implement trait `FnMut")
        })
        .expect("expected an FnMut diagnostic");
    let rock_lib::diagnostic::DiagnosticLocation::Source(span) = &diagnostic.location else {
        panic!("diagnostic should have a source location");
    };
    // The unsatisfied `M: FnMut` bound is the right operand's, not the call's.
    assert!(
        source[span.start..span.end].starts_with(">>-"),
        "span covers {:?}",
        &source[span.start..span.end]
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn trait_qualified_from_infers_implementation() {
    let output = crate::support::compile_and_run(
        r#"
main = !->
    result: String = From::from "hello"
    result.println!
    other: String = Into::into "world"
    other.println!
"#,
    );
    assert_eq!(output.trim(), "hello\nworld");
}

#[test]
fn trait_qualified_method_call_rejects_extra_arguments() {
    crate::support::compile_should_fail(
        r#"
main = !->
    other: String = Into::into "world", "extra"
    other.println!
"#,
        "`Into::into` takes 1 argument but 2 arguments were supplied",
    );
}

#[test]
fn trait_qualified_member_returning_a_function_absorbs_extra_arguments() {
    let output = crate::support::compile_and_run(
        r#"
trait Curry T
    ~@curry: T

impl Curry (I64 -> I64) for I64
    ~@curry = -> x -> x + self

main = !->
    sum: I64 = Curry::curry 40, 2
    sum.println!
"#,
    );
    assert_eq!(output.trim(), "42");
}

#[test]
fn test_trait_static_functions_through_primitive_type_paths() {
    let output = compile_and_run(
        r#"
main = !->
    n: I64 = I64::from 3
    n.println!
    f: F64 = F64::from 2.5
    f.println!
    parsed = I64::try_from "12"
    parsed.println!
    bad = I64::try_from "4x"
    bad.println!
"#,
    );
    assert_eq!(output, "3\n2.5\nOk(12)\nErr(InvalidDigit)\n");
}

#[test]
fn test_vec_from_path_call_selects_impl_by_argument_next_to_user_from_impl() {
    let output = compile_and_run(
        r#"
struct Celsius
    < degrees: I64

impl From Celsius for Vec I64
    from = value -> [value.degrees].into!

main = !->
    warm = Celsius
        degrees: 21
    values: Vec I64 = Vec::from warm
    values.len!.println!
    arrays: Vec I64 = Vec::from [1, 2, 3]
    arrays.len!.println!
"#,
    );
    assert_eq!(output, "1\n3\n");
}

#[test]
fn test_generic_owner_path_call_selects_from_impl_by_argument() {
    let output = compile_and_run(
        r#"
struct Labeled T
    < value: T
    < tag: I64

impl From I64 for Labeled I64
    from = value -> Labeled
        value: value
        tag: 1

impl From Bool for Labeled Bool
    from = value -> Labeled
        value: value
        tag: 2

main = !->
    number = Labeled::from 5
    flag = Labeled::from true
    number.tag.println!
    number.value.println!
    flag.tag.println!
    flag.value.println!
"#,
    );
    assert_eq!(output, "1\n5\n2\ntrue\n");
}

#[test]
fn test_generic_owner_path_call_with_ambiguous_from_impls_is_rejected() {
    compile_should_fail(
        r#"
struct Labeled T
    < value: T

impl From I64 for Labeled I64
    from = value -> Labeled
        value: value

impl From I64 for Labeled Bool
    from = value -> Labeled
        value: value > 0

main = !->
    labeled = Labeled::from 5
    labeled.value.println!
"#,
        "ambiguous constraint at quiescence: static trait member",
    );
}

#[test]
fn test_generic_owner_path_call_selects_from_impl_by_expected_type() {
    let output = compile_and_run(
        r#"
struct Labeled T
    < value: T

impl From I64 for Labeled I64
    from = value -> Labeled
        value: value

impl From I64 for Labeled Bool
    from = value -> Labeled
        value: value > 0

main = !->
    labeled: Labeled Bool = Labeled::from 5
    labeled.value.println!
"#,
    );
    assert_eq!(output, "true\n");
}

#[test]
fn test_generic_enum_owner_path_call_selects_from_impl_by_argument() {
    let output = compile_and_run(
        r#"
enum Reading T
    Value T

impl From I64 for Reading I64
    from = value -> Reading::Value value + 1

impl From Bool for Reading Bool
    from = value -> Reading::Value value

main = !->
    number = Reading::from 41
    flag = Reading::from true
    match number
        Reading::Value inner => inner.println!
    match flag
        Reading::Value inner => inner.println!
"#,
    );
    assert_eq!(output, "42\ntrue\n");
}
