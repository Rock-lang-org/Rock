use std::process::Command;
use std::sync::atomic::Ordering;

use crate::support::*;

#[test]
fn variant_arity_rejects_extra_std_payload_values() {
    let diagnostic = variant_arity_diagnostic(
        r#"
main = !->
    value = Some 1, 2
    ()
"#,
        "variant `Some` takes 1 value but 2 were supplied",
    );
    assert!(diagnostic.help.is_empty());
}

#[test]
fn variant_arity_rejects_missing_user_payload_values() {
    compile_should_fail(
        r#"
enum Shape
    Circle I64
    Rect I64, I64

main = !->
    shape = Shape::Rect 1
    ()
"#,
        "variant `Shape::Rect` takes 2 values but 1 was supplied",
    );
}

#[test]
fn variant_arity_rejects_extra_user_payload_values() {
    compile_should_fail(
        r#"
enum Shape
    Circle I64
    Rect I64, I64

main = !->
    shape = Shape::Circle 1, 2
    ()
"#,
        "variant `Shape::Circle` takes 1 value but 2 were supplied",
    );
}

#[test]
fn variant_arity_in_parentheses_suggests_grouping_the_variant_call() {
    let source = r#"
main = !->
    ok = 2
    pair = (Some 1, ok)
    pair.println!
"#;
    let diagnostic =
        variant_arity_diagnostic(source, "variant `Some` takes 1 value but 2 were supplied");
    let rock_lib::diagnostic::DiagnosticLocation::Source(span) = &diagnostic.location else {
        unreachable!("variant arity diagnostics must have a source span");
    };
    assert_eq!(&source[span.start..span.end], "Some 1, ok");

    for expr in ["(Some 1, ok)", "(ok, Some 1, ok)", "(Some 1, ok).println!"] {
        let source = format!("main = !->\n    ok = 2\n    pair = {expr}\n    ()\n");
        let diagnostic =
            variant_arity_diagnostic(&source, "variant `Some` takes 1 value but 2 were supplied");
        assert!(diagnostic
            .help
            .iter()
            .any(|help| help.contains("to build a tuple")));
    }
}

#[test]
fn variant_arity_rejects_unit_variant_payloads_without_tuple_help() {
    let diagnostic = variant_arity_diagnostic(
        "main = !->\n    value = (None 1, 2)\n    ()\n",
        "variant `None` takes 0 values but 2 were supplied",
    );
    assert!(diagnostic.help.is_empty());
}

#[test]
fn variant_arity_rejects_missing_named_payload_values() {
    for (fields, message) in [
        (
            "",
            "variant `Record::Pair` takes 2 values but 0 were supplied",
        ),
        (
            " first: 1",
            "variant `Record::Pair` takes 2 values but 1 was supplied",
        ),
    ] {
        let source = format!(
            "enum Record\n    Pair\n        first: I64\n        second: I64\n\n\
             main = !->\n    pair = Record::Pair{fields}\n    ()\n"
        );
        compile_should_fail(&source, message);
    }
}

#[test]
fn variant_arity_rejects_capitalized_payload_to_unit_variant() {
    compile_should_fail(
        r#"
struct Off

enum Signal
    Empty

main = !->
    signal = Signal::Empty Off
    ()
"#,
        "variant `Signal::Empty` takes 0 values but 1 was supplied",
    );
}

#[test]
fn variant_arity_does_not_replace_a_grouped_capitalized_payload() {
    compile_should_fail(
        r#"
struct Off

main = !->
    value = (Option::Some Off) 2
    ()
"#,
        "is not callable with these arguments",
    );
}

fn variant_arity_diagnostic(source: &str, message: &str) -> rock_lib::diagnostic::Diagnostic {
    use rock_lib::diagnostic::{DiagnosticCode, DiagnosticLocation};

    let id = TEST_COUNTER.fetch_add(1, Ordering::SeqCst);
    let dir = test_temp_dir(id);
    std::fs::create_dir_all(&dir).unwrap();
    let _cleanup = TestDirCleanup(dir.clone());
    let path = dir.join("test.rk");
    std::fs::write(&path, source).unwrap();
    let diagnostics = rock_codegen_llvm::compile(&test_config(path.clone(), dir))
        .expect_err("expected compilation to fail");
    let diagnostic = diagnostics
        .0
        .iter()
        .find(|diagnostic| diagnostic.message == message)
        .unwrap_or_else(|| panic!("expected diagnostic {message:?}, got {diagnostics:?}"));
    assert_eq!(diagnostic.code, Some(DiagnosticCode::Type));
    let DiagnosticLocation::Source(span) = &diagnostic.location else {
        panic!("expected a source diagnostic, got {diagnostic:?}");
    };
    assert_eq!(span.file_path, path);
    diagnostic.clone()
}

#[test]
fn test_enum_constructor_values_pipe_and_map() {
    let output = compile_and_run(
        r#"
wrap = value -> value |> Option::Some
constructor = -> Option::Some

main = !->
    result: Result I64, &Str = 42 |> Result::Ok
    result.println!
    (wrap 7).println!
    (wrap 'c').println!
    values: Vec _ = [1, 2].into!
    (values <&> Option::Some).println!
    empty: Option I64 = (None)!
    empty.println!
    make = constructor!
    (make 9).println!
"#,
    );
    assert_eq!(
        output,
        "Ok(42)\nSome(7)\nSome(c)\n[Some(1), Some(2)]\nNone\nSome(9)\n"
    );
}

#[test]
fn test_stored_multi_payload_constructor_value_from_docs() {
    let output = compile_and_run(
        r#"
enum Packet
    Data I64, &Str
    Empty

main = !->
    make_packet = Packet::Data
    packet = make_packet 7, "hello"
    match packet
        Packet::Data number, text => text.println!
        Packet::Empty => "empty".println!
"#,
    );
    assert_eq!(output, "hello\n");
}

#[test]
fn test_unapplied_payload_constructor_is_not_an_enum_value() {
    compile_should_fail(
        r#"
main = !->
    x: Option I64 = Option::Some
    ()
"#,
        "Type mismatch",
    );
}

#[test]
fn test_unapplied_generic_constructor_value_needs_its_payload_type() {
    compile_should_fail(
        r#"
main = !->
    make = Option::Some
"#,
        "ambiguous",
    );
}

#[test]
fn test_imported_multi_argument_constructor_value() {
    let output = compile_and_run(
        r#"
enum Pair T
    Both T, T
    Neither

> Pair::Both
> Pair::Neither

sum = pair -> match pair
    Pair::Both a, b => a + b
    Pair::Neither => 0

apply = f, a, b -> f a, b

main = !->
    (sum (apply Both, 2, 3)).println!
    make = Both
    (sum (make 4, 5)).println!
"#,
    );
    assert_eq!(output, "5\n9\n");
}

#[test]
fn test_enum_constructor_value_rejects_wrong_payload_type() {
    compile_should_fail(
        r#"
enum Number
    Value I64

main = !->
    value = 'c' |> Number::Value
"#,
        "function type mismatch",
    );
}

#[test]
fn test_qualified_constructor_call_accepts_capitalized_payload() {
    let output = compile_and_run(
        r#"
struct Payload

enum Envelope
    Wrapped Payload

enum Light
    Off

enum Signal
    Wrapped Light

main = !->
    wrapped = Envelope::Wrapped Payload
    match wrapped
        Envelope::Wrapped _ => 1.println!
    signal = Signal::Wrapped Light::Off
    match signal
        Signal::Wrapped Light::Off => 2.println!
"#,
    );
    assert_eq!(output, "1\n2\n");
}

#[test]
fn test_enum_constructor_values_survive_deleted_source_artifact() {
    let id = TEST_COUNTER.fetch_add(1, Ordering::SeqCst);
    let dir = test_temp_dir(id);
    std::fs::create_dir_all(dir.join("producer")).unwrap();
    let _cleanup = TestDirCleanup(dir.clone());
    let entry = dir.join("producer/lib.rk");
    std::fs::write(
        &entry,
        r#"
enum Package T
    Value T
    Empty

wrap = value -> value |> Package::Value
constructor = -> Package::Value

< Package
< Package::Value
< wrap
< constructor
"#,
    )
    .unwrap();
    let mut config = test_config(entry, dir.join("producer-build"));
    config.current_crate_name = Some("packages".to_string());
    config.crate_kind = rock_lib::CrateKind::Lib;
    config.no_link = true;
    let products = rock_codegen_llvm::compile_with_products(&config)
        .expect("producer should compile")
        .products
        .expect("producer products");
    let artifact = dir.join("packages.rkca");
    products.write_artifact_to_path(&artifact).unwrap();
    std::fs::remove_dir_all(dir.join("producer")).unwrap();

    let entry = dir.join("test.rk");
    std::fs::write(
        &entry,
        r#"
> packages::Package
> packages::Value

wrap = value -> value |> Value
unwrap = package -> match package
    Package::Value value => value
    Package::Empty => 0

main = !->
    (unwrap (wrap 42)).println!
    make = packages::Value
    (unwrap (make 7)).println!
    (unwrap (packages::wrap 8)).println!
    external_make = packages::constructor!
    (unwrap (external_make 9)).println!
"#,
    )
    .unwrap();
    let mut consumer = test_config(entry, dir.clone());
    consumer
        .extern_artifacts
        .push(("packages".to_string(), artifact));
    rock_codegen_llvm::compile(&consumer).expect("source-free payload variants should be callable");
    let output = Command::new(dir.join("test")).output().unwrap();
    assert!(output.status.success());
    assert_eq!(String::from_utf8_lossy(&output.stdout), "42\n7\n8\n9\n");
}

#[test]
fn test_enums() {
    let output = compile_example("enums");
    let lines: Vec<&str> = output.trim().lines().collect();
    assert_eq!(lines, ["red", "green", "blue"]);
}

#[test]
fn test_enum_match() {
    let output = compile_example("enum_match");
    let lines: Vec<&str> = output.trim().lines().collect();
    assert_eq!(lines[0], "1");
    assert_eq!(lines[1], "2");
    assert_eq!(lines[2], "3");
}

#[test]
fn test_enum_string_payload_pattern_reports_diagnostic() {
    compile_should_fail(
        r#"
enum Token
    Text &Str
    Other

main = ->
    token = Token::Text "x"
    match token
        Token::Text "x" => 1
        _ => 0
"#,
        "unsupported enum payload literal pattern",
    );
}

#[test]
fn test_impl_method_enum_payload_pattern_reports_diagnostic() {
    compile_should_fail(
        r#"
enum Token
    Text &Str
    Other

struct Wrapper
    < token: Token

impl Wrapper
    @check = ->
        match @token
            Token::Text "x" => 1
            _ => 0

main = ->
    wrapper = Wrapper
        token: Token::Text "x"
    wrapper.check!
"#,
        "unsupported enum payload literal pattern",
    );
}

#[test]
fn test_trait_default_enum_payload_pattern_reports_diagnostic() {
    compile_should_fail(
        r#"
enum Token
    Text &Str
    Other

struct Wrapper

trait ChecksToken
    @check: Token -> I64
    @check = token ->
        match token
            Token::Text "x" => 1
            _ => 0

impl ChecksToken for Wrapper

main = ->
    wrapper = Wrapper
    wrapper.check (Token::Text "x")
"#,
        "unsupported enum payload literal pattern",
    );
}

#[test]
fn test_guarded_noncopy_enum_payload_binding_reports_diagnostic() {
    compile_should_fail(
        r#"
struct Boxed
    < value: I64

enum MaybeBoxed
    Some Boxed
    None

main = ->
    item = MaybeBoxed::Some (Boxed
        value: 1)
    match item
        MaybeBoxed::Some value if 1 == 1 => value.value
        _ => 0
"#,
        "unsupported guarded non-copy enum payload binding",
    );
}

#[test]
fn test_enum_pattern_matching() {
    let output = compile_and_run(
        r#"
enum Option
    Some I64
    None

unwrap_or = x, default ->
    match x
        Option::Some val => val
        Option::None => default

main = ->
    a = Option::Some 42
    b = Option::None
    r1 = unwrap_or a, 0
    r2 = unwrap_or b, 99
    r1.println!
    r2.println!
    0
"#,
    );
    let lines: Vec<&str> = output.trim().lines().collect();
    assert_eq!(lines[0], "42");
    assert_eq!(lines[1], "99");
}

#[test]
fn test_enum_multiple_variants() {
    let output = compile_and_run(
        r#"
enum Color
    Red
    Green
    Blue

to_num = c ->
    match c
        Color::Red => 1
        Color::Green => 2
        Color::Blue => 3

main = ->
    r = Color::Red
    g = Color::Green
    b = Color::Blue
    to_num r .println!
    to_num g .println!
    to_num b .println!
    0
"#,
    );
    let lines: Vec<&str> = output.trim().lines().collect();
    assert_eq!(lines[0], "1");
    assert_eq!(lines[1], "2");
    assert_eq!(lines[2], "3");
}

#[test]
fn test_unqualified_same_named_enum_variant_pattern_uses_scrutinee_owner() {
    let output = compile_and_run(
        r#"
enum AlphaChoice
    Hit Bool
    Miss

enum DecoyChoiceA
    Hit Bool
    Miss

enum DecoyChoiceB
    Hit Bool
    Miss

enum DecoyChoiceC
    Hit Bool
    Miss

enum DecoyChoiceD
    Hit Bool
    Miss

enum DecoyChoiceE
    Hit Bool
    Miss

enum DecoyChoiceF
    Hit Bool
    Miss

enum DecoyChoiceG
    Hit Bool
    Miss

enum DecoyChoiceH
    Hit Bool
    Miss

enum DecoyChoiceI
    Hit Bool
    Miss

enum DecoyChoiceJ
    Hit Bool
    Miss

enum BetaChoice
    Hit I64
    Miss

score: BetaChoice -> I64
score = choice ->
    match choice
        Hit value => value + 1
        Miss => 0

main = ->
    score (BetaChoice::Hit 41) .println!
    0
"#,
    );
    assert_eq!(output.trim(), "42");
}

#[test]
fn test_unqualified_enum_variant_pattern_rejects_known_non_enum_scrutinee() {
    compile_should_fail(
        r#"
enum Choice
    Hit

main = ->
    match 1
        Hit => 1
        _ => 0
"#,
        "pattern type mismatch",
    );
}

#[test]
fn test_qualified_enum_variant_pattern_rejects_different_enum_with_same_variant_name() {
    compile_should_fail(
        r#"
enum A
    Hit I64
    Miss

enum B
    Hit I64
    Miss

score: A -> I64
score = value ->
    match value
        B::Hit n => n
        A::Hit n => n + 1
        A::Miss => 0

main = ->
    score (A::Hit 41)
"#,
        "pattern type mismatch",
    );
}

#[test]
fn test_unqualified_enum_variant_pattern_rejects_variant_missing_from_known_enum() {
    compile_should_fail(
        r#"
enum A
    Hit

enum B
    OnlyOnB

score: A -> I64
score = value ->
    match value
        OnlyOnB => 1
        Hit => 0

main = ->
    score A::Hit
"#,
        "pattern type mismatch",
    );
}

#[test]
fn test_bare_variant_constructor_names_the_qualified_path() {
    compile_should_fail(
        r#"
enum Shape
    Dot
    Line I64

wrap: I64 -> Shape
wrap = x -> Line x

main = !->
    wrap 1
    ()
"#,
        "unknown type 'Line'; enum variants are constructed with their enum path, such as `Shape::Line`",
    );
}

#[test]
fn test_prelude_variants_construct_and_match_without_enum_path() {
    let output = compile_and_run(
        r#"
wrap: I64 -> Option I64
wrap = x -> Some x

describe: Option I64 -> I64
describe = o -> match o
    Some v => v
    None => 0

main = !->
    (wrap 1).println!
    (describe (Some 4)).println!
    (describe None).println!
    r: Result I64, I64 = Err 3
    r.println!
"#,
    );
    assert_eq!(output.trim(), "Some(1)\n4\n0\nErr(3)");
}

#[test]
fn test_imported_variants_of_a_generic_enum() {
    let output = compile_and_run(
        r#"
enum Pair T
    Both T, T
    Neither

> Pair::Both
> Pair::Neither

sum: Pair I64 -> I64
sum = p -> match p
    Both a, b => a + b
    Neither => 0

main = !->
    (sum (Both 2, 3)).println!
    (sum Neither).println!
"#,
    );
    assert_eq!(output.trim(), "5\n0");
}

#[test]
fn test_imported_variant_as_payload_of_imported_variant() {
    let output = compile_and_run(
        r#"
enum Light
    On
    Off

> Light::Off

describe: Option Light -> &Str
describe = slot -> match slot
    Some Off => "off"
    Some Light::On => "on"
    None => "empty"

main = !->
    (describe (Some Off)).println!
    (describe (Some Light::On)).println!
    (describe None).println!
"#,
    );
    assert_eq!(output.trim(), "off\non\nempty");
}

#[test]
fn test_import_of_unknown_variant_is_reported() {
    compile_should_fail(
        r#"
enum Light
    On
    Off

> Light::Dim

main = !->
    ()
"#,
        "unresolved import 'Light::Dim'",
    );
}

#[test]
fn test_struct_shadows_prelude_variant_of_same_name() {
    let output = compile_and_run(
        r#"
struct Ok
    < v: I64

main = !->
    o = Ok
        v: 5
    o.v.println!
"#,
    );
    assert_eq!(output.trim(), "5");
}

#[test]
fn test_bare_payloadless_variant_is_reported_instead_of_crashing() {
    compile_should_fail(
        r#"
enum Light
    On
    Off

main = !->
    light: Light = Off
    ()
"#,
        "unknown type 'Off'; enum variants are constructed with their enum path, such as `Light::Off`",
    );
}

#[test]
fn test_unknown_struct_literal_is_reported() {
    compile_should_fail(
        r#"
main = !->
    point = Pointt
        x: 1
    ()
"#,
        "unknown type 'Pointt'",
    );
}

#[test]
fn test_explicit_variant_import_shadows_prelude_struct() {
    let output = compile_and_run(
        r#"
enum Event
    String

> Event::String

describe: Event -> I64
describe = event -> match event
    String => 7

main = !->
    event: Event = String
    (describe event).println!
"#,
    );
    assert_eq!(output.trim(), "7");
}

#[test]
fn test_variant_reexport_introduces_its_short_name_over_prelude() {
    let output = compile_and_run(
        r#"
enum Boxed
    Some I64

< Boxed::Some

main = !->
    boxed: Boxed = Some 7
    match boxed
        Some value => value.println!
"#,
    );
    assert_eq!(output.trim(), "7");
}

#[test]
fn test_invalid_variant_import_is_checked_before_alias_overwrite() {
    compile_should_fail(
        r#"
enum Light
    Off
enum Dark
    Dim

> Light::Dim
> Dark::Dim

main = !->
    ()
"#,
        "unresolved import 'Light::Dim'",
    );
}

#[test]
fn test_explicit_variant_import_conflicts_with_local_struct() {
    compile_should_fail(
        r#"
struct Some
    < value: I64

> std::control::option::Option::Some

main = !->
    ()
"#,
        "conflicting explicit declarations or imports for 'Some'",
    );
}

#[test]
fn test_explicit_variant_and_struct_imports_conflict_in_either_order() {
    for imports in [
        "> Event::String\n> std::string::owned::String",
        "> std::string::owned::String\n> Event::String",
    ] {
        compile_should_fail(
            &format!("enum Event\n    String\n\n{imports}\n\nmain = !->\n    ()\n"),
            "conflicting explicit declarations or imports for 'String'",
        );
    }
}

#[test]
fn test_variant_reexports_through_source_modules() {
    let id = TEST_COUNTER.fetch_add(1, Ordering::SeqCst);
    let dir = test_temp_dir(id);
    std::fs::create_dir_all(&dir).unwrap();
    let _cleanup = TestDirCleanup(dir.clone());
    std::fs::write(
        dir.join("lamps.rk"),
        "enum Light\n    Off\n    On\n\n< Light::Off\n",
    )
    .unwrap();
    std::fs::write(dir.join("facade.rk"), "> lamps::Off\n< Off\n").unwrap();
    std::fs::write(
        dir.join("test.rk"),
        r#"
mod facade
mod lamps
> facade::Off

main = !->
    light = Off
    match light
        Off => 7.println!
        _ => 0.println!
"#,
    )
    .unwrap();
    let config = test_config(dir.join("test.rk"), dir.clone());
    rock_codegen_llvm::compile(&config).expect("variant re-exports should resolve through source facades");
    let output = Command::new(dir.join("test")).output().unwrap();
    assert!(output.status.success());
    assert_eq!(String::from_utf8_lossy(&output.stdout).trim(), "7");
}

#[test]
fn test_variant_reexports_survive_deleted_source_artifacts() {
    let id = TEST_COUNTER.fetch_add(1, Ordering::SeqCst);
    let dir = test_temp_dir(id);
    std::fs::create_dir_all(dir.join("producer")).unwrap();
    let _cleanup = TestDirCleanup(dir.clone());
    let entry = dir.join("producer/lib.rk");
    std::fs::write(&entry, "mod signals\n< signals::Off\n").unwrap();
    std::fs::write(
        dir.join("producer/signals.rk"),
        "enum Light\n    Off\n    On\n\n< Light::Off\n",
    )
    .unwrap();
    let mut config = test_config(entry, dir.join("producer-build"));
    config.current_crate_name = Some("lamps".to_string());
    config.crate_kind = rock_lib::CrateKind::Lib;
    config.no_link = true;
    let products = rock_codegen_llvm::compile_with_products(&config)
        .expect("producer should compile")
        .products
        .expect("producer products");
    let artifact = dir.join("lamps.rkca");
    products.write_artifact_to_path(&artifact).unwrap();
    std::fs::remove_dir_all(dir.join("producer")).unwrap();

    let facade_entry = dir.join("facade.rk");
    std::fs::write(&facade_entry, "> lamps::Off\n< Off\n").unwrap();
    let mut facade_config = test_config(facade_entry.clone(), dir.join("facade-build"));
    facade_config.current_crate_name = Some("facade".to_string());
    facade_config.crate_kind = rock_lib::CrateKind::Lib;
    facade_config.no_link = true;
    facade_config
        .extern_artifacts
        .push(("lamps".to_string(), artifact.clone()));
    let facade_products = rock_codegen_llvm::compile_with_products(&facade_config)
        .expect("facade should re-export a dependency variant")
        .products
        .expect("facade products");
    let facade_artifact = dir.join("facade.rkca");
    facade_products
        .write_artifact_to_path(&facade_artifact)
        .unwrap();
    std::fs::remove_file(facade_entry).unwrap();

    for (name, import) in [
        ("explicit", "> lamps::Off"),
        ("glob", "> lamps::*"),
        ("nested", "> lamps::signals::Off"),
        ("transitive", "> facade::Off"),
    ] {
        let entry = dir.join(format!("{name}.rk"));
        std::fs::write(&entry, format!(
            "{import}\n\nmain = !->\n    light = Off\n    match light\n        Off => 7.println!\n        _ => 0.println!\n"
        )).unwrap();
        let mut consumer = test_config(entry, dir.clone());
        consumer
            .extern_artifacts
            .push(("lamps".to_string(), artifact.clone()));
        consumer
            .extern_artifacts
            .push(("facade".to_string(), facade_artifact.clone()));
        rock_codegen_llvm::compile(&consumer).expect("source-free variant export should import");
        let output = Command::new(dir.join(name)).output().unwrap();
        assert!(output.status.success());
        assert_eq!(String::from_utf8_lossy(&output.stdout).trim(), "7");
    }

    let qualified_entry = dir.join("qualified.rk");
    std::fs::write(&qualified_entry, "main = !->\n    light = facade::Off\n    match light\n        facade::Off => 7.println!\n        _ => 0.println!\n").unwrap();
    let mut qualified = test_config(qualified_entry, dir.clone());
    qualified
        .extern_artifacts
        .push(("lamps".to_string(), artifact));
    qualified
        .extern_artifacts
        .push(("facade".to_string(), facade_artifact));
    rock_codegen_llvm::compile(&qualified).expect("variant exports should also resolve by qualified path");
    let output = Command::new(dir.join("qualified")).output().unwrap();
    assert!(output.status.success());
    assert_eq!(String::from_utf8_lossy(&output.stdout).trim(), "7");
}
