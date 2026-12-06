use crate::{compile_and_run, compile_should_fail};

#[test]
fn inherent_static_function_wins_over_same_named_trait_member() {
    let output = compile_and_run(
        r#"
struct Meters
    < value: I64

impl Meters
    make: I64 -> Meters
    make = value ->
        Meters
            value: value

trait Build
    make: I64 -> Self

impl Build for Meters
    make = value ->
        Meters
            value: value + 1000

main = !->
    m = Meters::make 5
    m.value.println!
"#,
    );
    assert_eq!(output, "5\n");
}

#[test]
fn inherent_static_function_wins_when_trait_impl_is_declared_first() {
    let output = compile_and_run(
        r#"
struct Meters
    < value: I64

trait Build
    make: I64 -> Self

impl Build for Meters
    make = value ->
        Meters
            value: value + 1000

impl Meters
    make: I64 -> Meters
    make = value ->
        Meters
            value: value

main = !->
    m = Meters::make 5
    m.value.println!
"#,
    );
    assert_eq!(output, "5\n");
}

#[test]
fn inherent_static_function_wins_over_trait_members_on_generic_owner() {
    let output = compile_and_run(
        r#"
struct Wrapper T
    < value: T
    < tag: I64

impl Wrapper T
    make: T -> Wrapper T
    make = value ->
        Wrapper
            value: value
            tag: 0

trait Build T
    make: T -> Self

impl Build I64 for Wrapper I64
    make = value ->
        Wrapper
            value: value
            tag: 1

impl Build Bool for Wrapper Bool
    make = value ->
        Wrapper
            value: value
            tag: 2

main = !->
    number = Wrapper::make 5
    flag = Wrapper::make true
    number.tag.println!
    number.value.println!
    flag.tag.println!
    flag.value.println!
"#,
    );
    assert_eq!(output, "0\n5\n0\ntrue\n");
}

#[test]
fn trait_qualified_path_still_reaches_trait_member_next_to_inherent_one() {
    let output = compile_and_run(
        r#"
struct Meters
    < value: I64

impl Meters
    make: I64 -> Meters
    make = value ->
        Meters
            value: value

trait Build
    make: I64 -> Self

impl Build for Meters
    make = value ->
        Meters
            value: value + 1000

main = !->
    bare: Meters = Build::make 5
    bare.value.println!
    qualified = Meters::Build::make 7
    qualified.value.println!
"#,
    );
    assert_eq!(output, "1005\n1007\n");
}

#[test]
fn several_inherent_static_functions_with_one_name_stay_ambiguous() {
    compile_should_fail(
        r#"
struct Meters
    < value: I64

impl Meters
    make: I64 -> Meters
    make = value ->
        Meters
            value: value

impl Meters
    make: I64 -> Meters
    make = value ->
        Meters
            value: value + 1

trait Build
    make: I64 -> Self

impl Build for Meters
    make = value ->
        Meters
            value: value + 1000

main = !->
    m = Meters::make 5
    m.value.println!
"#,
        "ambiguous static method `Meters::make`: multiple implementations match",
    );
}

#[test]
fn trait_qualified_path_reaches_single_trait_member() {
    let output = compile_and_run(
        r#"
struct Meters
    < value: I64

trait Build
    make: I64 -> Self

impl Build for Meters
    make = value ->
        Meters
            value: value + 1000

main = !->
    qualified = Meters::Build::make 7
    qualified.value.println!
"#,
    );
    assert_eq!(output, "1007\n");
}

#[test]
fn trait_qualified_path_on_generic_owner_skips_inherent_function() {
    let output = compile_and_run(
        r#"
struct Wrapper T
    < value: T
    < tag: I64

impl Wrapper T
    make: T -> Wrapper T
    make = value ->
        Wrapper
            value: value
            tag: 0

trait Build T
    make: T -> Self

impl Build I64 for Wrapper I64
    make = value ->
        Wrapper
            value: value
            tag: 1

impl Build Bool for Wrapper Bool
    make = value ->
        Wrapper
            value: value
            tag: 2

main = !->
    number = Wrapper::Build::make 5
    flag = Wrapper::Build::make true
    number.tag.println!
    flag.tag.println!
"#,
    );
    assert_eq!(output, "1\n2\n");
}

#[test]
fn same_named_members_of_several_traits_stay_ambiguous_without_inherent_one() {
    compile_should_fail(
        r#"
struct Meters
    < value: I64

trait Build
    make: I64 -> Self

trait Craft
    make: I64 -> Self

impl Build for Meters
    make = value ->
        Meters
            value: value + 1000

impl Craft for Meters
    make = value ->
        Meters
            value: value + 2000

main = !->
    m = Meters::make 5
    m.value.println!
"#,
        "ambiguous static method `Meters::make`: multiple implementations match",
    );
}

#[test]
fn trait_qualified_path_selects_one_of_several_traits() {
    let output = compile_and_run(
        r#"
struct Meters
    < value: I64

trait Build
    make: I64 -> Self

trait Craft
    make: I64 -> Self

impl Build for Meters
    make = value ->
        Meters
            value: value + 1000

impl Craft for Meters
    make = value ->
        Meters
            value: value + 2000

main = !->
    built = Meters::Build::make 5
    crafted = Meters::Craft::make 5
    built.value.println!
    crafted.value.println!
"#,
    );
    assert_eq!(output, "1005\n2005\n");
}

#[test]
fn inherent_static_function_wins_on_enum_owner_and_as_value() {
    let output = compile_and_run(
        r#"
enum Reading
    Value I64

impl Reading
    make: I64 -> Reading
    make = value -> Reading::Value value

trait Build
    make: I64 -> Self

impl Build for Reading
    make = value -> Reading::Value value + 1000

main = !->
    called = Reading::make 5
    maker = Reading::make
    stored = maker 6
    qualified = Reading::Build::make 7
    match called
        Reading::Value inner => inner.println!
    match stored
        Reading::Value inner => inner.println!
    match qualified
        Reading::Value inner => inner.println!
"#,
    );
    assert_eq!(output, "5\n6\n1007\n");
}
