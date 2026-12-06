use crate::support::{compile_and_run, compile_should_fail_with_source_diagnostic};

#[test]
fn const_items_work_in_types_expressions_and_patterns() {
    let output = compile_and_run(
        r#"
const EMPTY: U8 = 255
const CAPACITY: U64 = 2 * 2
const INITIAL: (I64, [U8; CAPACITY]) = (7, [EMPTY; CAPACITY])

struct Buffer N: usize
    < data: [U8; N]

make: Buffer CAPACITY
make = -> Buffer
    data: [EMPTY; CAPACITY]

describe: U8 -> &Str
describe = tag ->
    match tag
        EMPTY => "empty"
        _ => "other"

main = !->
    buffer = make!
    %println (describe buffer.data[0])
    %println INITIAL.0
    %println buffer.data.len!
"#,
    );
    assert_eq!(output.trim(), "empty\n7\n4");
}

#[test]
fn const_items_evaluate_float_arithmetic() {
    let output = compile_and_run(
        r#"
const HALF: F64 = 1.0 / 2.0
main = !-> %println (HALF == 0.5)
"#,
    );
    assert_eq!(output.trim(), "true");
}

#[test]
fn const_items_evaluate_a_same_crate_operator_before_a_dependent_signature() {
    let output = compile_and_run(
        r#"
infix 5 <+>

trait Pick
    @<+>: I64 -> I64

const CAPACITY: I64 = 10 <+> 3

measure: [U8; CAPACITY] -> U64
measure = bytes -> bytes.len!

impl Pick for I64
    @<+> = other -> other

main = !->
    bytes: [U8; CAPACITY] = [0; CAPACITY]
    %println (measure bytes)
"#,
    );
    assert_eq!(output.trim(), "3");
}

#[test]
fn const_items_read_associated_and_trait_constants() {
    let output = compile_and_run(
        r#"
trait Limits
    const SIZE: U64
    const STEP: U64 = 2

struct Meters
    < distance: I64

impl Meters
    const ZERO: I64 = 0

impl Limits for Meters
    const SIZE: U64 = 10

limit: T -> U64 where T: Limits
limit = _value -> T::SIZE + T::STEP

main = !->
    zero = Meters
        distance: Meters::ZERO
    %println (limit zero)
    %println Meters::STEP
"#,
    );
    assert_eq!(output.trim(), "12\n2");
}

#[test]
fn const_items_reject_a_cycle_through_an_operator_body() {
    compile_should_fail_with_source_diagnostic(
        r#"
infix 5 <+>
trait Pick
    @<+>: I64 -> I64
const CAPACITY: I64 = 1 <+> 2
impl Pick for I64
    @<+> = _other -> CAPACITY
main = !-> ()
"#,
        "const cycle",
    );
}

#[test]
fn const_items_reject_a_concrete_trait_const_as_a_length() {
    compile_should_fail_with_source_diagnostic(
        r#"
trait Limits
    const SIZE: U64 = 4
struct Meters
    < value: I64
impl Limits for Meters
struct Invalid
    < bytes: [U8; Meters::SIZE]
main = !-> ()
"#,
        "cannot be an array length",
    );
}

#[test]
fn const_items_reject_a_concrete_trait_const_as_a_const_argument() {
    compile_should_fail_with_source_diagnostic(
        r#"
trait Limits
    const SIZE: U64 = 4
struct Meters
    < value: I64
impl Limits for Meters
struct Buffer N: usize
    < bytes: [U8; N]
main = !->
    buffer: Buffer Meters::SIZE = Buffer
        bytes: [0; 4]
    %println buffer.bytes.len!
"#,
        "cannot be a const generic argument",
    );
}

#[test]
fn const_items_reject_one_letter_names() {
    compile_should_fail_with_source_diagnostic(
        "const N: I64 = 4\nmain = !-> ()\n",
        "reserved for implicit generic parameters",
    );
}

#[test]
fn const_items_reject_runtime_calls() {
    compile_should_fail_with_source_diagnostic(
        "read = -> 1\nconst START: I64 = read!\nmain = !-> ()\n",
        "is not a constant expression",
    );
}

#[test]
fn const_items_reject_overflow() {
    compile_should_fail_with_source_diagnostic(
        "const TOO_BIG: U8 = 255 + 1\nmain = !-> ()\n",
        "integer overflow",
    );
}

#[test]
fn const_items_reject_cycles() {
    compile_should_fail_with_source_diagnostic(
        "const FIRST: I64 = SECOND\nconst SECOND: I64 = FIRST\nmain = !-> ()\n",
        "const cycle",
    );
}

#[test]
fn const_items_reject_same_scope_type_and_variant_conflicts() {
    compile_should_fail_with_source_diagnostic(
        "struct CODE\nconst CODE: I64 = 1\nmain = !-> ()\n",
        "name conflict",
    );
    compile_should_fail_with_source_diagnostic(
        "enum Status\n    OK\nconst OK: I64 = 1\nmain = !-> ()\n",
        "name conflict",
    );
}

#[test]
fn const_items_reject_negative_or_non_integer_lengths() {
    compile_should_fail_with_source_diagnostic(
        "const NEG: I64 = -1\nstruct Bad\n    < bytes: [U8; NEG]\nmain = !-> ()\n",
        "negative",
    );
    compile_should_fail_with_source_diagnostic(
        "const FLAG: Bool = true\nstruct Bad\n    < bytes: [U8; FLAG]\nmain = !-> ()\n",
        "non-negative integer",
    );
}

#[test]
fn const_items_preserve_screaming_case_enum_variants() {
    let output = compile_and_run(
        r#"
enum Status
    OK
    ERR

main = !->
    status = Status::OK
    match status
        Status::OK => %println "ok"
        Status::ERR => %println "err"
"#,
    );
    assert_eq!(output.trim(), "ok");
}

#[test]
fn const_items_unify_and_verify_deferred_array_lengths() {
    let output = compile_and_run(
        r#"
const CAP: U64 = 2 + 2
const ARR: [U8; CAP] = [1, 2, 3, 4]

main = !->
    local: [U8; CAP] = [10, 20, 30, 40]
    %println ARR[3]
    %println local[1]
"#,
    );
    assert_eq!(output.trim(), "4\n20");

    compile_should_fail_with_source_diagnostic(
        "const CAP: U64 = 2 + 2\nconst BAD: [U8; CAP] = [1, 2]\nmain = !-> ()\n",
        "mismatched array or const generic lengths",
    );
}

#[test]
fn const_items_reject_type_level_self_cycle() {
    compile_should_fail_with_source_diagnostic(
        "const ARR: [U8; ARR] = [0; 4]\nmain = !-> ()\n",
        "const cycle",
    );
}
