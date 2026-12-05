use crate::support::*;

#[test]
fn inherent_method_rejects_extra_arguments() {
    compile_should_fail(
        r#"
struct Counter
    < total: I64

impl Counter
    @plus: I64 -> I64
    @plus = n -> self.total + n

main = !->
    c = Counter
        total: 1
    c.plus 2, 3, 4 .println!
"#,
        "method 'plus' takes 1 argument but 3 were supplied",
    );
}

#[test]
fn multi_parameter_method_rejects_extra_arguments() {
    compile_should_fail(
        r#"
struct Counter
    < total: I64

impl Counter
    @add: I64 -> I64 -> I64
    @add = a, b -> self.total + a + b

main = !->
    c = Counter
        total: 1
    c.add 2, 3, 4 .println!
"#,
        "method 'add' takes 2 arguments but 3 were supplied",
    );
}

#[test]
fn trait_method_rejects_extra_arguments() {
    compile_should_fail(
        r#"
struct Counter
    < total: I64

trait Bump
    @bump: I64 -> I64

impl Bump for Counter
    @bump = n -> self.total + n

main = !->
    c = Counter
        total: 1
    c.bump 2, 3 .println!
"#,
        "method 'bump' takes 1 argument but 2 were supplied",
    );
}

#[test]
fn generic_bound_method_rejects_extra_arguments() {
    compile_should_fail(
        r#"
struct Counter
    < total: I64

trait Bump
    @bump: I64 -> I64

impl Bump for Counter
    @bump = n -> self.total + n

twice: T -> I64 where T: Bump
twice = value -> value.bump 2, 3

main = !->
    c = Counter
        total: 1
    (twice c).println!
"#,
        "method 'bump' takes 1 argument but 2 were supplied",
    );
}

#[test]
fn static_method_rejects_extra_arguments() {
    compile_should_fail(
        r#"
struct Counter
    < total: I64

impl Counter
    make: I64 -> Counter
    make = total -> Counter
        total: total

main = !->
    c = Counter::make 1, 2
    c.total.println!
"#,
        "Too many arguments: a value of type Counter cannot be called",
    );
}

#[test]
fn zero_parameter_method_rejects_an_argument() {
    compile_should_fail(
        r#"
struct Counter
    < total: I64

impl Counter
    @get: I64
    @get = -> self.total

main = !->
    c = Counter
        total: 1
    c.get 2 .println!
"#,
        "method 'get' takes 0 arguments but 1 was supplied",
    );
}

#[test]
fn macro_argument_list_reports_swallowed_method_arguments() {
    compile_should_fail(
        r#"
main = !->
    mut set = HashMap::new!
    set.insert 3, ()
    three = 3
    five = 5
    %println set.len!, " ", set.contains_key &three, " ", set.contains_key &five
"#,
        "method 'contains_key' takes 1 argument but 3 were supplied",
    );
}

#[test]
fn method_returning_a_function_applies_extra_arguments_to_the_result() {
    let output = compile_and_run(
        r#"
struct Counter
    < total: I64

impl Counter
    @adder: I64 -> (I64 -> I64)
    @adder = n -> x -> self.total + n + x

main = !->
    c = Counter
        total: 1
    c.adder 2, 3 .println!
"#,
    );
    assert_eq!(output.trim(), "6");
}
