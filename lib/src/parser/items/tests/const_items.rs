use crate::ast::TopLevel;
use crate::parser::{parse_string, ParseError};
use crate::Config;

#[test]
fn const_items_preserve_visibility_type_and_initializer() {
    let program = parse_string(
        "const CAPACITY: U64 = 16\n< const DEFAULT_SIZE: U64 = CAPACITY\n",
        &Config::default(),
    )
    .unwrap();
    let [TopLevel::ConstDecl(private), TopLevel::ConstDecl(public)] =
        program.module.top_levels.as_slice()
    else {
        panic!("expected two const items");
    };
    assert_eq!(private.name.name, "CAPACITY");
    assert!(!private.exported);
    assert_eq!(private.ty.type_name(), "U64");
    assert!(private.value.is_some());
    assert_eq!(public.name.name, "DEFAULT_SIZE");
    assert!(public.exported);
    assert!(public.value.is_some());
}

#[test]
fn const_items_reserve_single_uppercase_letters() {
    let error = parse_string("const N: I64 = 1\n", &Config::default()).unwrap_err();
    let ParseError::HardError(message, span) = error else {
        panic!("expected a span-aware const name error, got {error:?}");
    };
    assert!(message.contains("reserved for implicit generic parameters"));
    assert_eq!((span.start, span.end), (6, 7));
}
