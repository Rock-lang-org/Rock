//! A field and a zero-argument method may share a name: `x.name` reads the
//! field and `x.name!` calls the method (#343).

use crate::support::*;
use std::process::Command;
use std::sync::atomic::Ordering;

#[test]
fn field_access_prefers_field_over_same_named_method() {
    let output = compile_and_run(
        r#"
struct Table
    size: I64

impl Table
    new = -> Table
        size: 8

    @size: I64
    @size = -> self.size

    @twice: I64
    @twice = -> self.size * 2

    @half: I64
    @half = -> @size / 2

main = !->
    t = Table::new!
    t.twice!.println!
    t.half!.println!
    t.size!.println!
"#,
    );
    assert_eq!(output.trim(), "16\n4\n8");
}

#[test]
fn field_access_through_reference_prefers_field() {
    let output = compile_and_run(
        r#"
struct Table
    size: I64

impl Table
    new = -> Table
        size: 8

    @size: I64
    @size = -> self.size

    @plus_one: I64
    @plus_one = -> self.size + 1

main = !->
    t = Table::new!
    r = &t
    r.plus_one!.println!
    r.size!.println!
"#,
    );
    assert_eq!(output.trim(), "9\n8");
}

#[test]
fn generic_struct_field_access_prefers_field() {
    let output = compile_and_run(
        r#"
struct Boxed T
    value: T

impl Boxed T
    new: T -> Boxed T
    new = value ->
        Boxed
            value: value

    @value: &T
    @value = -> &self.value

    @peek: &T
    @peek = -> &self.value

main = !->
    b = Boxed::new 3
    b.value!.println!
    b.peek!.println!
"#,
    );
    assert_eq!(output.trim(), "3\n3");
}

#[test]
fn method_without_same_named_field_is_still_a_value() {
    let output = compile_and_run(
        r#"
struct Counter
    < value: I64

impl Counter
    @get: I64
    @get = -> @value

main = !->
    c = Counter
        value: 21
    get = c.get
    get!.println!
    c.value.println!
"#,
    );
    assert_eq!(output.trim(), "21\n21");
}

#[test]
fn imported_struct_accessor_calls_method_not_private_field() {
    let id = TEST_COUNTER.fetch_add(1, Ordering::SeqCst);
    let dir = test_temp_dir(id);
    std::fs::create_dir_all(&dir).unwrap();
    let _cleanup = TestDirCleanup(dir.clone());
    std::fs::write(
        dir.join("table.rk"),
        r#"< struct Table
    size: I64

impl Table
    new = -> Table
        size: 8

    @size: I64
    @size = -> self.size
"#,
    )
    .unwrap();
    std::fs::write(
        dir.join("test.rk"),
        r#"mod table

> table::Table

main = !->
    t = Table::new!
    t.size!.println!
"#,
    )
    .unwrap();

    let config = test_config(dir.join("test.rk"), dir.clone());
    rock_codegen_llvm::compile(&config).expect("Compilation failed");
    let output = run_test_command(&mut Command::new(dir.join("test")));

    assert!(output.status.success());
    assert_eq!(String::from_utf8_lossy(&output.stdout).trim(), "8");
}
