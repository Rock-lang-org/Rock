use crate::{lexer::Span, parser};

use super::*;

fn ident(name: &str) -> Ident {
    Ident {
        name: name.to_string(),
        span: Span::test(),
    }
}

fn type_inner(name: &str) -> ParseTypeInner {
    ParseTypeInner {
        name: name.to_string(),
        generics: vec![],
        span: Span::test(),
    }
}

fn named_type(name: &str) -> ParseType {
    ParseType::Type(type_inner(name))
}

fn module(is_inline: bool, top_levels: Vec<TopLevel>) -> Module {
    Module {
        name: None,
        top_levels,
        is_inline,
        filepath: None,
    }
}

fn assert_ast_fixture_formats(source: &str, expected: &str) {
    let program = parser::parse_string(source, &crate::Config::default())
        .expect("fixture source should parse before formatting");
    let formatted = format(FormatInput::module(&program.module));
    assert_eq!(formatted, expected);

    let reparsed = parser::parse_string(&formatted, &crate::Config::default())
        .expect("formatted fixture should remain parseable");
    assert_eq!(format(FormatInput::module(&reparsed.module)), expected);
}

#[test]
fn format_input_formats_module_like_convenience_function() {
    let formatted_module = module(
        true,
        vec![TopLevel::StructDecl(StructDecl {
            name: type_inner("Box"),
            generic_params: vec![],
            fields: vec![StructDeclField {
                name: ident("value"),
                ty: ParseType::Unit(crate::lexer::Span::test()),
                public: false,
                default: None,
            }],
            exported: false,
            language_item: None,
        })],
    );

    assert_eq!(
        format(FormatInput::module(&formatted_module)),
        "struct Box\n    value : ()\n"
    );
}

#[test]
fn format_mixed_multiline_pipeline_preserves_stage_boundaries() {
    assert_ast_fixture_formats(
        "main = ->\n    values\n        <&> normalize\n        .foldl step, initial\n        |> finish\n",
        "main = -> ((values <&> normalize).foldl step, initial) |> finish\n",
    );
}

#[test]
fn format_repeat_array_literal() {
    assert_ast_fixture_formats(
        "main  =  ->\n    values:[U8;4] = [1 + 2;4]\n    0\n",
        "main = ->\n    values: [U8; 4] = [1 + 2; 4]\n    0\n",
    );
}

#[test]
fn format_call_argument_holes() {
    assert_ast_fixture_formats(
        "main  =  ->\n    section = combine 1,_,3\n    0\n",
        "main = ->\n    section = combine 1, _, 3\n    0\n",
    );
}

#[test]
fn format_function_shorthand_uses_desugared_lambda_shape() {
    let source = "plus_one = (+ 1)\n";
    let program = parser::parse_string(source, &crate::Config::default())
        .expect("function shorthand should parse before formatting");

    assert_eq!(
        format(FormatInput::program(&program)),
        "plus_one = x -> x + 1\n"
    );
}

#[test]
fn format_unit_returning_lambda_preserves_arrow() {
    assert_ast_fixture_formats("discard = value!->value\n", "discard = value !-> value\n");
}

#[test]
fn format_native_range_forms() {
    assert_ast_fixture_formats(
            "ranges = ->\n    a=1..4\n    b=1..=4\n    c=..4\n    d=..=4\n    e=1..\n    f=..\n",
            "ranges = ->\n    a = 1..4\n    b = 1..=4\n    c = ..4\n    d = ..=4\n    e = 1..\n    f = ..\n",
        );
}

#[test]
fn format_hkt_surface_syntax_roundtrips() {
    let source = "trait Functor for F _\n\nstruct Compose (F _), (G _), A\n\ntype ResultWith E = \\T -> Result T, E\n\nimpl Functor for Result _, E\n\napply_f: F A -> A where F _: Functor\nconstructor_identity: F A -> F A where F _\nidentity: T -> T\n";
    let program = parser::parse_string(source, &crate::Config::default())
        .expect("HKT syntax should parse before formatting");
    let formatted = format(FormatInput::program(&program));
    let reparsed = parser::parse_string(&formatted, &crate::Config::default())
        .expect("formatted HKT syntax should parse");
    assert_eq!(format(FormatInput::program(&reparsed)), formatted);
}

#[test]
fn format_preserves_constructor_valued_associated_type_binders() {
    let source = "trait Families\n    type Family _, _\n";
    let program = parser::parse_string(source, &crate::Config::default())
        .expect("constructor-valued associated type should parse before formatting");

    assert_eq!(format(FormatInput::module(&program.module)), source);
}

#[test]
fn format_language_item_protocols_preserves_all_markers() {
    let source = "lang sized\n< trait Sized\nlang drop\n< trait Drop\n    lang method\n    drop : I64\nlang index\n< trait Index\n    lang output\n    type Output\n    lang method\n    index : I64\nlang try\n< trait Try\n    lang output\n    type Output\n    lang residual\n    type Residual\n    lang branch\n    branch : I64\nlang from_residual\n< trait FromResidual\n    lang method\n    from_residual : I64\nlang control_flow\n< enum ControlFlow\n    lang break\n    Break\n    lang continue\n    Continue\n";

    assert_ast_fixture_formats(source, source);
}

#[test]
fn format_language_item_method_marker_is_emitted_once_for_same_named_signature_and_method() {
    for source in [
        "trait Carrier\n    lang method\n    split : I64\n    split = -> 0\n",
        "trait Carrier\n    split : I64\n    lang method\n    split = -> 0\n",
    ] {
        let program = parser::parse_string(source, &crate::Config::default())
            .expect("same-named trait signature and default method should parse");
        let formatted = format(FormatInput::module(&program.module));

        assert_eq!(
            formatted
                .lines()
                .filter(|line| *line == "    lang method")
                .count(),
            1,
            "formatted source:\n{formatted}",
        );

        let reparsed = parser::parse_string(&formatted, &crate::Config::default())
            .expect("formatted source should parse");
        let TopLevel::TraitDecl(trait_decl) = &reparsed.module.top_levels[0] else {
            panic!("expected a trait declaration");
        };
        assert_eq!(trait_decl.language_items.members.len(), 1);
        assert_eq!(
            trait_decl.language_items.members[0].kind,
            LanguageItemMemberKind::Method,
        );
        assert_eq!(trait_decl.language_items.members[0].member_name, "split");
    }
}

#[test]
fn format_input_formats_program_like_convenience_function() {
    let program = Program {
        module: module(
            true,
            vec![TopLevel::FunctionSig(FunctionSig {
                name: ident("main"),
                sig: ParseType::Function(vec![named_type("I64")]),
                where_clauses: vec![],
                self_receiver: None,
                is_unsafe: false,
                exported: false,
                link_name: None,
            })],
        ),
    };

    assert_eq!(format(FormatInput::program(&program)), "main : I64\n");
}

#[test]
fn format_context_formats_modules_without_global_state() {
    let indented_module = module(
        false,
        vec![TopLevel::StructDecl(StructDecl {
            name: type_inner("Box"),
            generic_params: vec![],
            fields: vec![StructDeclField {
                name: ident("value"),
                ty: ParseType::Unit(crate::lexer::Span::test()),
                public: false,
                default: None,
            }],
            exported: false,
            language_item: None,
        })],
    );
    let function_type_module = module(
        true,
        vec![TopLevel::FunctionSig(FunctionSig {
            name: ident("map"),
            sig: ParseType::Function(vec![
                named_type("I64"),
                ParseType::Function(vec![named_type("Bool"), named_type("I64")]),
                ParseType::Unit(crate::lexer::Span::test()),
            ]),
            where_clauses: vec![],
            self_receiver: None,
            is_unsafe: false,
            exported: false,
            link_name: None,
        })],
    );

    let mut reused_context = FormatContext::new();
    assert_eq!(
        reused_context.format(FormatInput::module(&indented_module)),
        "    struct Box\n        value : ()\n"
    );
    assert_eq!(
        reused_context.format(FormatInput::module(&function_type_module)),
        "map : I64 -> (Bool -> I64) -> ()\n"
    );

    let mut independent_context = FormatContext::new();
    assert_eq!(
        independent_context.format(FormatInput::module(&function_type_module)),
        "map : I64 -> (Bool -> I64) -> ()\n"
    );
}
