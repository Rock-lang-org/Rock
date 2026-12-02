use std::sync::atomic::Ordering;

use crate::support::*;

#[test]
fn test_nested_bind_callback_can_pipe_to_result_constructor() {
    let output = compile_and_run(
        r#"
> std::concurrency::thread::spawn

infix 9 >|
>| = a, mut f -> a <&> (>>- &mut f)

main = !->
    values: Vec _ = [
        spawn (-> 1)
        spawn (-> 2)
    ].into!
    values >| (.join!) >| (+ 1 |> Result::Ok) .println!
"#,
    );
    assert_eq!(output, "[Ok(2), Ok(3)]\n");
}

#[test]
fn test_bad_nested_bind_callback_is_reported_before_print_ambiguity() {
    let source = r#"
infix 9 >|
>| = a, mut f -> a <&> (>>- &mut f)

run = !->
    values: Vec (Option I64) = [
        Option::Some 1
    ].into!
    (values >| (+ 1)).println!

main = !-> run!
"#;
    let id = TEST_COUNTER.fetch_add(1, Ordering::SeqCst);
    let dir = test_temp_dir(id);
    std::fs::create_dir_all(&dir).unwrap();
    let entry = dir.join("test.rk");
    std::fs::write(&entry, source).unwrap();
    let result = rock_codegen_llvm::compile(&test_config(entry, dir.clone()));
    let _ = std::fs::remove_dir_all(&dir);
    let diagnostics = result.expect_err("plain integer callback must not satisfy nested bind");
    let messages = diagnostics
        .0
        .iter()
        .map(|d| d.message.as_str())
        .collect::<Vec<_>>();
    assert_eq!(messages.len(), 1, "{messages:?}");
    assert!(
        messages[0].contains("FnMut I64, (Option _)"),
        "{messages:?}"
    );
    assert!(!messages[0].contains("quiescence"), "{messages:?}");
}

#[test]
fn test_receiver_helper_with_unresolved_chained_caller_stays_polymorphic() {
    let output = compile_and_run(
        r#"
show = value !-> value.println!
identity = value -> value

main = !->
    show 42
    show (identity 'c')
"#,
    );
    assert_eq!(output, "42\nc\n");
}

#[test]
fn test_signatureless_curried_function_calls_captured_callables() {
    let output = compile_and_run(
        r#"
apply_both = f, g ~>
    g (f 1)

compose = f, g, x ~>
    g f x

main = !->
    (apply_both (+ 1), (* 10)).println!
    staged = apply_both (+ 2)
    (staged (* 10)).println!
    above_two = compose (+ 1), (n -> n > 2)
    (above_two 2).println!
    (above_two 1).println!
"#,
    );

    assert_eq!(
        output.trim().lines().collect::<Vec<_>>(),
        ["20", "30", "true", "false"]
    );
}

#[test]
fn test_signatureless_tuple_destructuring_is_constrained_by_call_site() {
    let output = compile_and_run(
        r#"
product = pair ->
    (a, b) = pair
    a * b

main = !->
    (product (3, 4)).println!
"#,
    );
    assert_eq!(output.trim(), "12");
}

#[test]
fn test_signatureless_method_receiver_is_constrained_by_call_site() {
    let output = compile_and_run(
        r#"
run_mode = mode -> mode.as_str!

main = ->
    mode = String::from "listen"
    run_mode &mode .println!
    0
"#,
    );

    assert_eq!(output.trim(), "listen");
}

#[test]
fn test_signatureless_higher_order_helper_is_instantiated_at_two_targets() {
    let output = compile_and_run(
        r#"
apply = value, mapper -> mapper value

increment = value -> value + 1
identity_bool = value ->
    if value
        true
    else
        false

main = ->
    first = apply 41, increment
    second = apply true, identity_bool
    first.println!
    second.println!
    0
"#,
    );

    assert_eq!(
        output.trim().lines().collect::<Vec<_>>(),
        vec!["42", "true"]
    );
}

#[test]
fn test_signatureless_curried_partial_application_propagates_nested_return() {
    compile_should_pass(
        r#"
enum Wrapped
    Value I64
    Empty

impl Wrapped
    ~@unwrap_or_zero = ->
        match self
            Wrapped::Value value => value
            Wrapped::Empty => 0

wrap = state, value ~>
    Wrapped::Value (state + value)

apply = value, mapper -> mapper value

main = ->
    wrapped = apply 42, (wrap 0)
    wrapped.unwrap_or_zero!.println!
    0
"#,
    );
}

#[test]
fn test_signatureless_callback_infers_mut_reference_parameter() {
    let output = compile_and_run(
        r#"
dispatch = mut target, callback ->
    callback target
    0

main = ->
    mut value = 0
    dispatch &mut value, (slot -> *slot = 41)
    value.println!
    0
"#,
    );

    assert_eq!(output.trim(), "41");
}

#[test]
fn test_signatureless_named_callback_receives_call_site_receiver_type() {
    let output = compile_and_run(
        r#"
struct First
struct Second

impl First
    @write_all: &[U8] -> I64
    @write_all = bytes -> ~ArrayLen bytes

impl Second
    @write_all: &[U8] -> I64
    @write_all = _ -> 99

dispatch = mut target, callback ->
    bytes = [1 as U8, 2 as U8]
    callback &mut target, &bytes[..], 0

forward = output, bytes, _ -> output.write_all bytes

main = !->
    dispatch First, forward .println!
"#,
    );
    assert_eq!(output.trim(), "2");
}

#[test]
fn test_signatureless_io_callback_receiver_is_inferred_through_result_loop() {
    let output = compile_and_run(
        r#"
> std::io::Write
> std::io::stdout
> std::io::IoError

struct Source

impl Source
    @recv: &mut [U8] -> Result I64, I64
    @recv = _ -> Result::Ok 0

receive_with = stream, mut target, write ->
    mut buffer = [0; 4]
    mut total = 0
    while true
        match stream.recv &mut buffer
            Result::Ok count =>
                if count <= 0
                    return total
                else
                    match write &mut target, &buffer[..count], count
                        Result::Ok written => total = total + written
                        Result::Err _ => return total
            Result::Err _ => return total
    total

discard = _, _, count ->
    if true
        Result::Ok count
    else
        Result::Err IoError::Os 1

impl Source
    @consume = -> receive_with Source, 0, discard
    @consume_stdout = -> receive_with Source, stdout!, write_stdout

write_stdout = output, bytes, _ -> output.write_all bytes

main = !->
    source = Source
    source.consume!.println!
    source.consume_stdout!.println!
"#,
    );
    assert_eq!(output.trim().lines().collect::<Vec<_>>(), vec!["0", "0"]);
}

#[test]
fn test_signatureless_forward_try_and_hkt_map_are_inferred() {
    let output = compile_and_run(
        r#"
finish_connection = ->
    value = source!?
    wrapped = if true
        Result::Ok value
    else
        Result::Err 0
    wrapped.map (item -> item + 1)

source = ->
    if true
        Result::Ok 41
    else
        Result::Err 0

main = ->
    result = finish_connection!
    match result
        Result::Ok value => value.println!
        Result::Err err => err.println!
    0
"#,
    );

    assert_eq!(output.trim(), "42");
}

#[test]
fn test_signatureless_chained_hkt_operators_defer_unknown_constructor_heads() {
    let output = compile_and_run(
        r#"
source = ->
    if true
        Result::Ok 41
    else
        Result::Err 0
convert_error = value -> value == 0

finish = ->
    total = 1
    source!
        <!> convert_error
        <&> _ -> total + 41

main = ->
    finish!.println!
    0
"#,
    );

    assert_eq!(output.trim(), "Ok(42)");
}

#[test]
fn test_signatureless_deferred_method_argument_uses_call_parameter_type() {
    let output = compile_and_run(
        r#"
struct Left
struct Right

impl Left
    @make = -> 41

impl Right
    @make = -> true

consume: I64 -> Result I64, I64
consume = value -> Result::Ok value

wrapper = value ->
    result = consume value.make!
    result

main = ->
    wrapper Left .println!
    0
"#,
    );
    assert_eq!(output.trim(), "Ok(41)");
}

#[test]
fn test_signatureless_deferred_method_constrains_argument_from_concrete_parameter() {
    let output = compile_and_run(
        r#"
struct Sink

impl Sink
    @write: I64 -> I64
    @write = value -> value

    @write_bytes: &mut [U8] -> I64
    @write_bytes = _ -> 42

struct Wrapper
    < sink: Sink

impl Wrapper
    @forward = value -> self.sink.write value

    @forward_bytes = ->
        mut bytes = [0; 4]
        self.sink.write_bytes &mut bytes

forward_unknown = sink ->
    mut bytes = [0; 4]
    sink.write_bytes &mut bytes

main = ->
    wrapper = Wrapper
        sink: Sink
    wrapper.forward 41 .println!
    wrapper.forward_bytes!.println!
    forward_unknown Sink .println!
    0
"#,
    );

    assert_eq!(
        output.trim().lines().collect::<Vec<_>>(),
        vec!["41", "42", "42"]
    );
}

#[test]
fn test_signatureless_ambiguous_method_still_reports_diagnostic() {
    compile_should_fail(
        r#"
trait First
    @ping: () -> I64

trait Second
    @ping: () -> I64

struct Service

impl First for Service
    @ping = -> 1

impl Second for Service
    @ping = -> 2

run = value -> value.ping!

main = ->
    run Service
    0
"#,
        "Ambiguous selection",
    );
}

#[test]
fn test_signatureless_mutual_recursion_remains_monomorphic() {
    let output = compile_and_run(
        r#"
even = value ->
    if value == 0
        true
    else
        odd (value - 1)

odd = value ->
    if value == 0
        false
    else
        even (value - 1)

main = ->
    even 10 .println!
    odd 10 .println!
    0
"#,
    );

    assert_eq!(
        output.trim().lines().collect::<Vec<_>>(),
        vec!["true", "false"]
    );
}

#[test]
fn test_signatureless_direct_recursion_registers_specialization_before_body() {
    let output = compile_and_run(
        r#"
count_down = value ->
    if value == 0
        42
    else
        count_down (value - 1)

main = ->
    count_down 3 .println!
    0
"#,
    );

    assert_eq!(output.trim(), "42");
}

#[test]
fn test_signatureless_literal_helper_compares_with_i32_value() {
    let output = compile_and_run(
        r#"
four = -> 4

code = -> 4 as I32

main = !->
    c = code!
    if c != four!
        0.println!
    else
        1.println!
"#,
    );
    assert_eq!(output.trim(), "1");
}

#[test]
fn test_signatureless_literal_helper_defaults_without_integer_context() {
    let output = compile_and_run(
        r#"
four = -> 4

main = !->
    four!.println!
    (four! + 1).println!
"#,
    );
    assert_eq!(output.trim(), "4\n5");
}

#[test]
fn test_signatureless_literal_helper_adds_to_i32_value() {
    let output = compile_and_run(
        r#"
four = -> 4
code = -> 3 as I32

main = !->
    z = code! + four!
    if z == (7 as I32)
        1.println!
"#,
    );
    assert_eq!(output.trim(), "1");
}

#[test]
fn test_explicit_i64_literal_helper_is_not_coerced_to_i32() {
    compile_should_fail(
        r#"
four: () -> I64
four = -> 4
code = -> 4 as I32

main = !->
    if code! != four!
        1.println!
"#,
        "No implementation found",
    );
}

#[test]
fn test_signatureless_function_generalizes_when_callers_disagree() {
    let output = compile_and_run(
        r#"
show = x !-> x.println!

main = !->
    show "hi"
    show 'c'
    show 42
"#,
    );

    assert_eq!(output, "hi\nc\n42\n");
}

#[test]
fn test_signatureless_static_from_generalizes_when_callers_disagree() {
    let output = compile_and_run(
        r#"
show = x !->
    text = String::from x
    text.println!

main = !->
    show "hi"
    show 'c'
"#,
    );

    assert_eq!(output, "hi\nc\n");
}

#[test]
fn test_uncalled_signatureless_trait_method_receiver_generalizes() {
    let output = compile_and_run(
        r#"
show = x !-> x.println!

main = !->
    "ok".println!
"#,
    );

    assert_eq!(output, "ok\n");
}

#[test]
fn test_signatureless_receiver_generalizes_over_parameterized_trait_member() {
    let output = compile_and_run(
        r#"
struct Left
struct Right

trait Tag T
    @tag: T -> String

impl Tag I64 for Left
    @tag = n -> String::from "left with int"

impl Tag Char for Right
    @tag = c -> String::from "right with char"

tag_with = x, y -> x.tag y

main = !->
    (tag_with Left, 1).println!
    (tag_with Right, 'c').println!
"#,
    );

    assert_eq!(output, "left with int\nright with char\n");
}

#[test]
fn test_signatureless_field_access_rejects_disagreeing_caller_type() {
    compile_should_fail(
        r#"
struct Point
    < v: I64

show_v = x !-> x.v.println!

main = !->
    show_v (Point v: 1)
    show_v 'c'
"#,
        "argument to 'show_v' does not match its inferred parameter type: Type mismatch: Point vs Char",
    );
}

#[test]
fn test_signatureless_tuple_index_parameter_is_seeded_from_callers() {
    let output = compile_and_run(
        r#"
first = pair !-> pair.0.println!

main = !->
    first (1, 2)
    first (3, 4)
"#,
    );

    assert_eq!(output, "1\n3\n");
}

#[test]
fn test_signatureless_tuple_index_rejects_disagreeing_caller_type() {
    compile_should_fail(
        r#"
first = pair !-> pair.0.println!

main = !->
    first (1, 2)
    first 'c'
"#,
        "argument to 'first' does not match its inferred parameter type",
    );
}

#[test]
fn test_signatureless_enum_match_rejects_disagreeing_caller_type() {
    compile_should_fail(
        r#"
enum Color
    Red
    Green

name = color !->
    match color
        Color::Red => "red".println!
        Color::Green => "green".println!

main = !->
    name Color::Red
    name 'c'
"#,
        "Type mismatch: Char vs Color",
    );
}

#[test]
fn test_uncalled_signatureless_functor_helper_generalizes_over_constructor() {
    let output = compile_and_run(
        r#"
infix 9 >|
>| = a, f -> a <&> (>>- f)

map_all = a, f -> a <&> f

main = !->
    "ok".println!
"#,
    );

    assert_eq!(output, "ok\n");
}

#[test]
fn test_signatureless_functor_helper_is_reused_across_constructors() {
    let output = compile_and_run(
        r#"
map_all = a, f -> a <&> f

main = !->
    mut v: Vec I64 = Vec::new!
    v.push 1
    v.push 2
    (map_all v, (+ 1)).println!
    (map_all (Some 5), (* 2)).println!
"#,
    );

    assert_eq!(output, "[2, 3]\nSome(10)\n");
}

#[test]
fn test_uncalled_signatureless_helper_borrowing_its_callback_generalizes() {
    let output = compile_and_run(
        r#"
infix 9 >|
>| = a, mut f -> a <&> (>>- &mut f)

main = !->
    "ok".println!
"#,
    );

    assert_eq!(output, "ok\n");
}

#[test]
fn test_signatureless_operator_chain_instantiates_each_use() {
    // The second `>|` receives the first one's still-unsolved result: callers
    // must not be merged into one monomorphic header.
    let output = compile_and_run(
        r#"
> std::concurrency::thread::spawn

infix 9 >|
>| = a, mut f -> a <&> (>>- &mut f)

main = !->
    handles: Vec _ = [
        spawn (-> 1)
        spawn (-> 2)
        spawn (-> 3)
    ].into!
    (handles >| (.join!) >| (x -> Result::Ok (x * 10))).println!
"#,
    );

    assert_eq!(output.trim(), "[Ok(10), Ok(20), Ok(30)]");
}

#[test]
fn test_signatureless_operator_is_reused_at_different_constructors() {
    let output = compile_and_run(
        r#"
infix 9 >|
>| = a, mut f -> a <&> (>>- &mut f)

main = !->
    options: Vec (Option I64) = [
        Option::Some 1
        Option::None
    ].into!
    results: Vec (Result String, I64) = [
        Result::Ok (String::from "ab")
        Result::Err 7
    ].into!
    (options >| (x -> Option::Some (x + 1))).println!
    (results >| (text -> Result::Ok text.len!)).println!
"#,
    );

    assert_eq!(output.trim(), "[Some(2), None]\n[Ok(2), Err(7)]");
}

#[test]
fn test_moved_hole_typed_handles_through_borrowing_helper_report_move() {
    compile_should_fail(
        r#"
> std::concurrency::thread::spawn

join_all = a, f -> a <&> (>>- &f)

main = !->
    handles: Vec _ = [
        spawn (-> 1)
        spawn (-> 2)
    ].into!
    (join_all handles, (.join!)).println!
    (join_all handles, (.join!)).println!
"#,
        "use of moved value `handles`",
    );
}

#[test]
fn test_borrowed_callback_keeps_fn_bound_through_mutable_borrow() {
    let output = compile_and_run(
        r#"
> std::functional::Fn

run_fn: F -> () where F: Fn I64, ()
run_fn = f !-> f 1

forward = mut f !-> run_fn &mut f

main = !->
    forward (x !-> x.println!)
"#,
    );
    assert_eq!(output, "1\n");
}

#[test]
fn test_borrowed_callback_rejects_fn_mut_closure_for_fn_bound() {
    compile_should_fail(
        r#"
> std::functional::Fn

run_fn: F -> () where F: Fn I64, ()
run_fn = f !-> f 1

forward = mut f !-> run_fn &mut f

main = !->
    count = 0
    forward (x !-> count = count + x)
    count.println!
"#,
        "Fn",
    );
}

#[test]
fn test_signatureless_operator_helper_through_signatureless_caller() {
    let output = compile_and_run(
        r#"
square = x -> x * x

hypot_sq = a, b ->
    aa = square a
    bb = square b
    aa + bb

main = !->
    hypot_sq 3, 4 .println!
"#,
    );
    assert_eq!(output.trim(), "25");
}

#[test]
fn test_signatureless_dereference_is_seeded_from_callers() {
    let output = compile_and_run(
        r#"
bump = r !-> *r = *r + 1

main = !->
    mut n = 1
    bump &mut n
    local = r !-> *r = *r * 10
    local &mut n
    n.println!
"#,
    );
    assert_eq!(output.trim(), "20");
}

#[test]
fn test_signatureless_generic_struct_field_is_seeded_from_callers() {
    let output = compile_and_run(
        r#"
struct Pair A, B
    < first: A
    < second: B

swap = pair -> Pair
    first: pair.second
    second: pair.first

main = !->
    p = swap Pair
        first: 1
        second: "one"
    p.first.println!
    p.second.println!
"#,
    );
    assert_eq!(output.trim().lines().collect::<Vec<_>>(), vec!["one", "1"]);
}

#[test]
fn test_signatureless_field_receiver_of_imported_struct() {
    let dir = test_temp_dir(TEST_COUNTER.fetch_add(1, Ordering::SeqCst));
    std::fs::create_dir_all(&dir).unwrap();
    let _cleanup = TestDirCleanup(dir.clone());
    let library = dir.join("dep.rk");
    std::fs::write(
        &library,
        r#"
< struct Req
    < target: String

run: F -> I64 where F: Fn Req, I64
< run = f -> f (Req target: "abc".into!)
"#,
    )
    .unwrap();
    let artifact = dir.join("dep.rkca");
    let mut config = test_config(library, dir.clone());
    config.current_crate_name = Some("dep".into());
    config.crate_kind = rock_lib::CrateKind::Lib;
    config.no_link = true;
    config.emit_object = Some(dir.join("dep.o"));
    let mut products = rock_codegen_llvm::compile_with_products(&config)
        .unwrap()
        .products
        .unwrap();
    products.link.object_path = Some(std::path::PathBuf::from("dep.o"));
    products.write_artifact_to_path(&artifact).unwrap();

    // `request` is only fixed by the imported struct; its field type must
    // reach the method receiver that was typed before the field resolved.
    let entry = dir.join("main.rk");
    std::fs::write(
        &entry,
        "> dep::run\n\nhandle = request ->\n    request.target.len!\n\nmain = -> run handle\n",
    )
    .unwrap();
    let mut config = test_config(entry, dir.clone());
    config.extern_artifacts.push(("dep".into(), artifact));
    rock_codegen_llvm::compile(&config).unwrap();
    let output = run_test_command(&mut std::process::Command::new(dir.join("main")));
    assert_eq!(output.status.code(), Some(3));
}
