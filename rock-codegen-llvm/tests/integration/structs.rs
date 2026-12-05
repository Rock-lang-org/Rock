use crate::support::*;

#[test]
fn test_vec_raw_len_field_access_is_rejected_outside_impl() {
    compile_should_fail(
        r#"
main = ->
    mut v = Vec::new!
    v.push 1
    x = v.raw_len
    0
"#,
        "Field 'raw_len' of struct 'Vec' is private",
    );
}

#[test]
fn test_string_raw_len_field_access_is_rejected_outside_impl() {
    compile_should_fail(
        r#"
main = ->
    s = String::from "hello"
    x = s.raw_len
    0
"#,
        "Field 'raw_len' of struct 'String' is private",
    );
}

#[test]
fn test_public_struct_field_access_succeeds_outside_impl() {
    let output = compile_and_run(
        r#"
struct Point
    < x: I64
    < y: I64

main = ->
    p = Point
        x: 10
        y: 20
    p.x.println!
    p.y.println!
    0
"#,
    );

    let lines: Vec<&str> = output.trim().lines().collect();
    assert_eq!(lines, vec!["10", "20"]);
}

#[test]
fn test_private_struct_field_access_is_rejected_outside_impl() {
    compile_should_fail(
        r#"
struct Point
    < x: I64
    y: I64

impl Point
    make = x, y ->
        Point
            x: x
            y: y

main = ->
    p = Point::make 10, 20
    p.y.println!
    0
"#,
        "Field 'y' of struct 'Point' is private",
    );
}

#[test]
fn test_private_struct_field_access_is_rejected_through_inferred_receiver() {
    compile_should_fail(
        r#"
struct Point
    < x: I64
    y: I64

impl Point
    make = x, y ->
        Point
            x: x
            y: y

get_y = p -> p.y

main = ->
    p = Point::make 10, 20
    get_y p .println!
    0
"#,
        "Field 'y' of struct 'Point' is private",
    );
}

#[test]
fn test_private_struct_field_access_succeeds_inside_own_impl() {
    let output = compile_and_run(
        r#"
struct Point
    < x: I64
    y: I64

impl Point
    make = x, y ->
        Point
            x: x
            y: y
    @sum = -> @x + @y

main = ->
    p = Point::make 10, 20
    p.sum! .println!
    0
"#,
    );

    assert_eq!(output.trim(), "30");
}

#[test]
fn test_private_struct_construction_is_rejected_outside_impl() {
    compile_should_fail(
        r#"
struct Point
    < x: I64
    y: I64

main = ->
    p = Point
        x: 10
        y: 20
    p.x.println!
    0
"#,
        "Cannot construct struct 'Point' because it has private fields",
    );
}

#[test]
fn test_private_struct_construction_succeeds_inside_own_impl() {
    let output = compile_and_run(
        r#"
struct Point
    < x: I64
    y: I64

impl Point
    make = x, y ->
        Point
            x: x
            y: y

main = ->
    p = Point::make 10, 20
    p.x.println!
    0
"#,
    );

    assert_eq!(output.trim(), "10");
}

#[test]
fn test_private_struct_pattern_is_rejected_outside_impl() {
    compile_should_fail(
        r#"
struct Point
    < x: I64
    y: I64

impl Point
    make = x, y ->
        Point
            x: x
            y: y

inspect = p ->
    match p
        Point y: _ => 0

main = ->
    p = Point::make 10, 20
    inspect p .println!
    0
"#,
        "Field 'y' of struct 'Point' is private",
    );
}

#[test]
fn test_private_struct_pattern_succeeds_inside_own_impl() {
    let output = compile_and_run(
        r#"
struct Point
    < x: I64
    y: I64

impl Point
    make = x, y ->
        Point
            x: x
            y: y
    @sum = ->
        match *self
            Point x: x, y: y => x + y

main = ->
    p = Point::make 10, 20
    p.sum! .println!
    0
"#,
    );

    assert_eq!(output.trim(), "30");
}

#[test]
fn test_struct_pattern_checks_refutable_field_subpatterns() {
    let output = compile_and_run(
        r#"
struct Point
    < x: I64
    < y: I64

main = !->
    p = Point
        x: 10
        y: 20
    result = match p
        Point x: 9, y: _ => 0
        Point x: 10, y: y => y
        _ => -1
    result.println!
"#,
    );
    assert_eq!(output.trim(), "20");
}

#[test]
fn test_struct_pattern_rejects_mismatched_struct_type() {
    compile_should_fail(
        r#"
struct Point
    < x: I64

struct Other
    < x: I64

main = ->
    p = Point
        x: 10
    match p
        Other x: x => x
        Point x: x => x + 1
"#,
        "pattern type mismatch",
    );
}

#[test]
fn test_generic_struct_pattern_infers_scrutinee_type() {
    let output = compile_and_run(
        r#"
struct Box T
    < value: T

unwrap = box ->
    match box
        Box value: value => value + 1

main = ->
    unwrap (Box
        value: 10) .println!
    0
"#,
    );

    let lines: Vec<&str> = output.trim().lines().collect();
    assert_eq!(lines[0], "11");
}

#[test]
fn test_generic_struct_pattern_binds_non_i64_payload() {
    let output = compile_and_run(
        r#"
struct Box T
    < value: T

unwrap = box ->
    match box
        Box value: value => value

main = ->
    unwrap (Box
        value: "hello") .println!
    0
"#,
    );

    let lines: Vec<&str> = output.trim().lines().collect();
    assert_eq!(lines[0], "hello");
}

#[test]
fn test_trait_default_method_substitutes_trait_generic_struct_pattern_types() {
    let output = compile_and_run(
        r#"
struct Box T
    < value: T

struct Counter
    < seed: I64

trait UnwrapBox T
    @unwrap: Box T -> T
    @unwrap = boxed ->
        match boxed
            Box value: value => value

impl UnwrapBox I64 for Counter

main = ->
    receiver = Counter
        seed: 0
    boxed = Box
        value: 7
    unwrapped = receiver.unwrap boxed
    unwrapped.println!
    0
"#,
    );

    let lines: Vec<&str> = output.trim().lines().collect();
    assert_eq!(lines[0], "7");
}

#[test]
fn test_all_public_struct_construction_succeeds_outside_impl() {
    compile_should_pass(
        r#"
struct Point
    < x: I64
    < y: I64

main = ->
    p = Point
        x: 10
        y: 20
    p.x.println!
    0
"#,
    );
}

#[test]
fn test_field_access_looks_through_every_reference_layer() {
    let output = compile_and_run(
        r#"
struct Celsius
    < degrees: I64

struct Pair A
    < left: A
    < right: A

impl Show for &Celsius
    @show = -> self.degrees.show!

read_twice: &&Celsius -> I64
read_twice = celsius -> celsius.degrees

main = !->
    warm = Celsius
        degrees: 21
    (&warm).show!.println!
    shared = &warm
    (read_twice &shared).println!
    twice = &shared
    thrice = &twice
    thrice.degrees.println!
    pair = Pair
        left: 1
        right: 2
    pair_ref = &pair
    (&pair_ref).right.println!
"#,
    );

    assert_eq!(output, "21\n21\n21\n2\n");
}

#[test]
fn test_field_assignment_through_nested_mutable_references() {
    let output = compile_and_run(
        r#"
struct Counter
    < count: I64

bump: &mut &mut Counter -> ()
bump = counter -> counter.count = counter.count + 1

main = !->
    mut counter = Counter
        count: 1
    mut inner = &mut counter
    bump &mut inner
    bump &mut inner
    counter.count.println!
"#,
    );

    assert_eq!(output, "3\n");
}

#[test]
fn test_double_ampersand_means_two_references() {
    let output = compile_and_run(
        r#"
struct Counter
    < count: I64

read: &&Counter -> I64
read = counter -> counter.count

bump: &&mut Counter -> ()
bump = counter -> (**counter).count = counter.count + 1

main = !->
    mut counter = Counter
        count: 1
    (read (&&counter)).println!
    writable = &&mut counter
    bump writable
    counter.count.println!
    updated = &&counter
    (**updated).count.println!
    number = 7
    &&copied = &&number
    copied.println!
    tripled = & &&counter
    (***tripled).count.println!
    (true && false).println!
    (true &&false).println!
    both = (&& true)
    (both false).println!
"#,
    );

    assert_eq!(output, "1\n2\n2\n7\n2\nfalse\nfalse\nfalse\n");
}

#[test]
fn test_any_number_of_reference_and_dereference_layers() {
    let mut source = String::from(
        "struct Counter\n    < count: I64\n\nmain = !->\n    value = 7\n    counter = Counter\n        count: 3\n",
    );
    let mut expected = String::new();
    for depth in 1..=16 {
        let amps = "&".repeat(depth);
        let stars = "*".repeat(depth);
        // Type, prefix expression, dereference, pattern and field access, all
        // written without spaces so the lexer sees runs of `&&` and `**`.
        source.push_str(&format!(
            "    r{depth}: {amps}I64 = {amps}value\n    ({stars}r{depth}).println!\n    {amps}p{depth} = {amps}value\n    p{depth}.println!\n    c{depth} = {amps}counter\n    c{depth}.count.println!\n",
        ));
        expected.push_str("7\n7\n3\n");
    }

    assert_eq!(compile_and_run(&source), expected);
}
