use crate::ast::*;
use crate::lexer::Span;
use crate::parser::items::tests::common::lex_test;
use crate::parser::items::*;
use crate::parser::*;
use crate::Config;

#[test]
fn reference_pattern_immutable() {
    let input = "&a";
    let tokens = lex_test(input);
    let config = Config::default();

    let (rest, pattern) = pattern.process(ParseCtx::from(&tokens, &config)).unwrap();

    assert_eq!(
        pattern,
        Pattern {
            binding: None,
            kind: PatternKind::Reference {
                pattern: Box::new(Pattern {
                    binding: None,
                    kind: PatternKind::Ident(IdentPattern {
                        name: Ident {
                            name: "a".to_string(),
                            span: Span::test()
                        },
                        mut_: false,
                    })
                }),
                mutable: false,
            }
        }
    );

    assert_eq!(rest.len(), 0);
}

#[test]
fn reference_pattern_mutable() {
    let input = "&mut a";
    let tokens = lex_test(input);
    let config = Config::default();

    let (rest, pattern) = pattern.process(ParseCtx::from(&tokens, &config)).unwrap();

    assert_eq!(
        pattern,
        Pattern {
            binding: None,
            kind: PatternKind::Reference {
                pattern: Box::new(Pattern {
                    binding: None,
                    kind: PatternKind::Ident(IdentPattern {
                        name: Ident {
                            name: "a".to_string(),
                            span: Span::test()
                        },
                        mut_: false,
                    })
                }),
                mutable: true,
            }
        }
    );

    assert_eq!(rest.len(), 0);
}

#[test]
fn reference_pattern_mutable_caret() {
    let input = "&^ a";
    let tokens = lex_test(input);
    let config = Config::default();

    let (rest, pattern) = pattern.process(ParseCtx::from(&tokens, &config)).unwrap();

    assert_eq!(
        pattern,
        Pattern {
            binding: None,
            kind: PatternKind::Reference {
                pattern: Box::new(Pattern {
                    binding: None,
                    kind: PatternKind::Ident(IdentPattern {
                        name: Ident {
                            name: "a".to_string(),
                            span: Span::test()
                        },
                        mut_: false,
                    })
                }),
                mutable: true,
            }
        }
    );

    assert_eq!(rest.len(), 0);
}

#[test]
fn reference_pattern_nested_tuple() {
    let input = "&(a, b)";
    let tokens = lex_test(input);
    let config = Config::default();

    let (rest, pattern) = pattern.process(ParseCtx::from(&tokens, &config)).unwrap();

    match pattern.kind {
        PatternKind::Reference {
            mutable,
            pattern: inner,
        } => {
            assert!(!mutable);
            match inner.kind {
                PatternKind::Tuple(patterns) => {
                    assert_eq!(patterns.len(), 2);
                }
                _ => panic!(
                    "Expected tuple pattern inside reference, got {:?}",
                    inner.kind
                ),
            }
        }
        _ => panic!("Expected reference pattern, got {:?}", pattern.kind),
    }

    assert_eq!(rest.len(), 0);
}

#[test]
fn reference_pattern_double_ampersand_nests_two_references() {
    let config = Config::default();
    for (input, inner_mutable) in [("&&a", false), ("&&mut a", true)] {
        let tokens = lex_test(input);
        let (rest, parsed) = pattern.process(ParseCtx::from(&tokens, &config)).unwrap();

        let PatternKind::Reference {
            pattern: inner,
            mutable: false,
        } = parsed.kind
        else {
            panic!("{input}: expected an outer shared reference, got {parsed:?}");
        };
        let PatternKind::Reference {
            pattern: binding,
            mutable,
        } = inner.kind
        else {
            panic!("{input}: expected an inner reference, got {inner:?}");
        };
        assert_eq!(mutable, inner_mutable, "{input}");
        assert!(
            matches!(&binding.kind, PatternKind::Ident(ident) if ident.name.name == "a"),
            "{input}: {binding:?}"
        );
        assert_eq!(rest.len(), 0, "{input}");
    }
}
