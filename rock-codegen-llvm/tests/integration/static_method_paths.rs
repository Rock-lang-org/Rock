use std::sync::atomic::Ordering;

use rock_lib::diagnostic::DiagnosticLocation;

use crate::support::{test_config, test_temp_dir, TestDirCleanup, TEST_COUNTER};
use crate::{compile_and_run, compile_should_fail};

/// Compiles `source`, expecting it to fail with exactly `message` reported on
/// the source text `path`, and with no ambiguity error left over from an
/// unresolved path.
fn assert_missing_trait_impl(source: &str, message: &str, path: &str) {
    let id = TEST_COUNTER.fetch_add(1, Ordering::SeqCst);
    let dir = test_temp_dir(id);
    std::fs::create_dir_all(&dir).unwrap();
    let _cleanup = TestDirCleanup(dir.clone());
    let source_path = dir.join("test.rk");
    std::fs::write(&source_path, source).unwrap();
    let diagnostics = rock_codegen_llvm::compile(&test_config(source_path.clone(), dir))
        .expect_err("expected compilation to fail");
    let messages = diagnostics
        .0
        .iter()
        .map(|diagnostic| diagnostic.message.as_str())
        .collect::<Vec<_>>();
    assert!(
        messages
            .iter()
            .all(|message| !message.contains("ambiguous type")),
        "unexpected ambiguity diagnostic: {messages:?}"
    );
    let diagnostic = diagnostics
        .0
        .iter()
        .find(|diagnostic| diagnostic.message == message)
        .unwrap_or_else(|| panic!("expected diagnostic {message:?}, got {messages:?}"));
    let DiagnosticLocation::Source(span) = &diagnostic.location else {
        panic!("expected a source diagnostic, got {diagnostic:?}");
    };
    assert_eq!(span.file_path, source_path);
    assert_eq!(&source[span.start..span.end], path);
}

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

// `Owner::Trait::member` names its trait like `<Owner as Trait>::member`: a
// missing impl is a trait obligation reported on the path, not an
// unresolved name (#375).
#[test]
fn trait_qualified_path_without_impl_reports_missing_trait() {
    assert_missing_trait_impl(
        r#"
struct Owner
    < value: I64

trait Build
    make: I64 -> Self

main = !->
    o = Owner::Build::make 5
    o.value.println!
"#,
        "type `Owner` does not implement trait `Build` (required by static trait member)",
        "Owner::Build::make",
    );
}

#[test]
fn trait_qualified_path_without_impl_ignores_inherent_function() {
    assert_missing_trait_impl(
        r#"
struct Owner
    < value: I64

impl Owner
    make: I64 -> Owner
    make = value ->
        Owner
            value: value

trait Build
    make: I64 -> Self

main = !->
    o = Owner::Build::make 5
    o.value.println!
"#,
        "type `Owner` does not implement trait `Build` (required by static trait member)",
        "Owner::Build::make",
    );
}

#[test]
fn trait_qualified_path_without_impl_ignores_other_traits_member() {
    assert_missing_trait_impl(
        r#"
struct Owner
    < value: I64

trait Build
    make: I64 -> Self

trait Craft
    make: I64 -> Self

impl Craft for Owner
    make = value ->
        Owner
            value: value

main = !->
    o = Owner::Build::make 5
    o.value.println!
"#,
        "type `Owner` does not implement trait `Build` (required by static trait member)",
        "Owner::Build::make",
    );
}

#[test]
fn trait_qualified_path_without_impl_on_generic_owner() {
    assert_missing_trait_impl(
        r#"
struct Wrapper T
    < value: T

trait Build
    make: I64 -> Self

main = !->
    w: Wrapper I64 = Wrapper::Build::make 5
    w.value.println!
"#,
        "type `Wrapper I64` does not implement trait `Build` (required by static trait member)",
        "Wrapper::Build::make",
    );
}

#[test]
fn trait_qualified_path_without_impl_on_enum_owner() {
    assert_missing_trait_impl(
        r#"
enum Reading
    Value I64

trait Build
    make: I64 -> Self

main = !->
    r = Reading::Build::make 5
    match r
        Reading::Value inner => inner.println!
"#,
        "type `Reading` does not implement trait `Build` (required by static trait member)",
        "Reading::Build::make",
    );
}

#[test]
fn trait_qualified_path_reaches_blanket_impl() {
    let output = compile_and_run(
        r#"
struct Owner
    < value: I64

trait Scale
    scale: I64 -> I64

impl Scale for T
    scale = value -> value * 10

main = !->
    scaled = Owner::Scale::scale 5
    scaled.println!
"#,
    );
    assert_eq!(output, "50\n");
}

#[test]
fn trait_qualified_path_without_impl_on_primitive_owner() {
    assert_missing_trait_impl(
        r#"
trait Build
    make: I64 -> Self

main = !->
    n = I64::Build::make 5
    n.println!
"#,
        "type `I64` does not implement trait `Build` (required by static trait member)",
        "I64::Build::make",
    );
}

#[test]
fn trait_qualified_path_without_impl_of_generic_trait() {
    assert_missing_trait_impl(
        r#"
struct Owner
    < value: I64

trait Build T
    make: T -> Self

main = !->
    o = Owner::Build::make 5
    o.value.println!
"#,
        "type `Owner` does not implement trait `Build I64` (required by static trait member)",
        "Owner::Build::make",
    );
}

#[test]
fn trait_qualified_path_without_impl_of_default_member() {
    assert_missing_trait_impl(
        r#"
struct Owner
    < value: I64

trait Scale
    scale: I64 -> I64
    scale = value -> value * 10

main = !->
    scaled = Owner::Scale::scale 5
    scaled.println!
"#,
        "type `Owner` does not implement trait `Scale` (required by static trait member)",
        "Owner::Scale::scale",
    );
}

#[test]
fn trait_qualified_path_reaches_default_member_of_implemented_trait() {
    let output = compile_and_run(
        r#"
struct Owner
    < value: I64

trait Scale
    scale: I64 -> I64
    scale = value -> value * 10
    offset: I64 -> I64

impl Scale for Owner
    offset = value -> value + 1

main = !->
    scaled = Owner::Scale::scale 5
    scaled.println!
"#,
    );
    assert_eq!(output, "50\n");
}
