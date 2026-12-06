use crate::support::*;

#[test]
fn test_std_tuple_show_prints_elements_in_order() {
    let output = compile_and_run(
        r#"
main = ->
    (7, 70).println!
    (1, true, 'c', "s", (String::from "x"), (2, 3)).println!
    (1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16).println!
    ok: Result I64, I64 = Ok 2
    pair = ((Some 1), ok)
    shown = pair.show!
    shown.println!
    0
"#,
    );

    assert_eq!(
        output.trim(),
        "(7, 70)\n(1, true, c, s, x, (2, 3))\n\
         (1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16)\n\
         (Some(1), Ok(2))"
    );
}

#[test]
fn test_std_tuple_equality_and_hash() {
    let output = compile_and_run(
        r#"
main = ->
    %println ((1, 2) == (1, 2)), " ", ((1, 2) == (1, 3)), " ", ((1, 2) != (2, 1))
    (((String::from "a"), 1) == ((String::from "a"), 1)).println!
    long = (1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16)
    (long == (1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16)).println!
    (long == (1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 0)).println!
    %println ((1, 2).hash! == (1, 2).hash!), " ", ((1, 2).hash! != (2, 1).hash!)
    0
"#,
    );

    assert_eq!(
        output.trim(),
        "true false true\ntrue\ntrue\nfalse\ntrue true"
    );
}

#[test]
fn test_std_tuples_satisfy_generic_bounds() {
    let output = compile_and_run(
        r#"
describe: T -> String where T: Show, T: Eq, T: Hash
describe = value -> %format value, " ", (value == value)

main = ->
    (describe (1, 'x')).println!
    0
"#,
    );

    assert_eq!(output.trim(), "(1, x) true");
}

#[test]
fn test_std_show_for_references_delegates_to_the_referent() {
    let output = compile_and_run(
        r#"
show_twice: T -> String where T: Show
show_twice = value -> %format value, value

main = ->
    x = 5
    r = &x
    rr = &r
    r.println!
    rr.println!
    (show_twice r).println!
    text = String::from "hi"
    (&text).println!
    "literal".println!
    0
"#,
    );

    assert_eq!(output.trim(), "5\n5\n55\nhi\nliteral");
}
