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

// A member taking `self` named through `Owner::Trait::member` (or
// `Trait::member`) is called like `<Owner as Trait>::member`, with the
// receiver as its first argument, for every receiver mode.
#[test]
fn trait_qualified_path_calls_receiver_members() {
    let output = compile_and_run(
        r#"
struct Owner
    < value: I64

trait Describe
    @describe: I64 -> I64
    ^@bump: I64 -> ()
    ~@consume: I64
    @twice: I64
    @twice = -> self.value_of! * 2
    @value_of: I64

impl Describe for Owner
    @describe = extra -> self.value + extra
    ^@bump = by -> self.value = self.value + by
    ~@consume = -> self.value
    @value_of = -> self.value

generic: T -> I64 where T: Describe
generic = value -> T::Describe::describe &value, 100

main = !->
    mut o = Owner
        value: 5
    (Owner::Describe::describe &o, 1).println!
    Owner::Describe::bump &mut o, 10
    Describe::bump &mut o, 100
    (Owner::Describe::twice &o).println!
    describe = Owner::Describe::describe
    (describe &o, 2).println!
    (generic (Owner value: 40)).println!
    (Owner::Describe::consume o).println!
"#,
    );
    assert_eq!(output, "6\n230\n117\n140\n115\n");
}

#[test]
fn trait_qualified_path_without_impl_of_shared_receiver_member() {
    assert_missing_trait_impl(
        r#"
struct Owner
    < value: I64

trait Describe
    @describe: I64 -> I64

main = !->
    o = Owner
        value: 5
    (Owner::Describe::describe &o, 1).println!
"#,
        "type `Owner` does not implement trait `Describe` (required by static trait member)",
        "Owner::Describe::describe",
    );
}

#[test]
fn trait_qualified_path_without_impl_of_mutable_receiver_member() {
    assert_missing_trait_impl(
        r#"
struct Owner
    < value: I64

trait Describe
    ^@bump: I64 -> ()

main = !->
    mut o = Owner
        value: 5
    Owner::Describe::bump &mut o, 10
    o.value.println!
"#,
        "type `Owner` does not implement trait `Describe` (required by static trait member)",
        "Owner::Describe::bump",
    );
}

#[test]
fn trait_qualified_path_without_impl_of_moving_receiver_member() {
    assert_missing_trait_impl(
        r#"
struct Owner
    < value: I64

trait Describe
    ~@consume: I64

main = !->
    o = Owner
        value: 5
    (Owner::Describe::consume o).println!
"#,
        "type `Owner` does not implement trait `Describe` (required by static trait member)",
        "Owner::Describe::consume",
    );
}

#[test]
fn trait_qualified_path_on_unbounded_generic_owner_reports_missing_bound() {
    assert_missing_trait_impl(
        r#"
trait Describe
    @describe: I64 -> I64

generic: T -> I64
generic = value -> T::Describe::describe &value, 100

main = !->
    (generic 5).println!
"#,
        "type `T` does not implement trait `Describe` (required by static trait member)",
        "T::Describe::describe",
    );
    assert_missing_trait_impl(
        r#"
trait Build
    make: I64 -> Self

generic: I64 -> T
generic = value -> T::Build::make value

main = !->
    built: I64 = generic 5
    built.println!
"#,
        "type `T` does not implement trait `Build` (required by static trait member)",
        "T::Build::make",
    );
    assert_missing_trait_impl(
        r#"
trait Describe
    ^@bump: I64 -> ()

generic: T -> T
generic = mut value ->
    T::Describe::bump &mut value, 1
    value

main = !->
    (generic 5).println!
"#,
        "type `T` does not implement trait `Describe` (required by static trait member)",
        "T::Describe::bump",
    );
    assert_missing_trait_impl(
        r#"
trait Describe
    ~@consume: I64

generic: T -> I64
generic = value -> T::Describe::consume value

main = !->
    (generic 5).println!
"#,
        "type `T` does not implement trait `Describe` (required by static trait member)",
        "T::Describe::consume",
    );
}

// Only a missing impl is reported for a generic owner: a blanket impl whose
// where-bound `T` satisfies, or a supertrait bound, still reaches the member.
#[test]
fn trait_qualified_path_on_generic_owner_reaches_blanket_and_supertrait_impls() {
    let output = compile_and_run(
        r#"
trait Other
    @other: I64

trait Describe
    @describe: I64 -> I64

impl Describe for X where X: Other
    @describe = extra -> self.other! + extra

trait Sub where Self: Describe
    @sub: I64

impl Other for I64
    @other = -> *self * 2

impl Sub for I64
    @sub = -> 0

via_blanket: T -> I64 where T: Other
via_blanket = value -> T::Describe::describe &value, 1

via_supertrait: T -> I64 where T: Sub
via_supertrait = value -> T::Describe::describe &value, 2

main = !->
    (via_blanket 5).println!
    (via_supertrait 7).println!
    (I64::Describe::describe &3, 1).println!
"#,
    );
    assert_eq!(output, "11\n16\n7\n");
}

// Stored path values and inherent paths forward a `&mut` receiver by
// reborrowing it.
#[test]
fn receiver_member_path_values_reborrow_mutable_receivers() {
    let output = compile_and_run(
        r#"
struct Owner
    < value: I64

impl Owner
    ^@grow: I64 -> ()
    ^@grow = by -> self.value = self.value + by

trait Describe
    ^@bump: I64 -> ()

impl Describe for Owner
    ^@bump = by -> self.value = self.value + by

main = !->
    mut o = Owner
        value: 0
    bump = Owner::Describe::bump
    bump &mut o, 1
    bump &mut o, 10
    grow = Owner::grow
    grow &mut o, 100
    Owner::grow &mut o, 1000
    o.value.println!
"#,
    );
    assert_eq!(output, "1111\n");
}
