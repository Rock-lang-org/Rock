use super::*;

/// `double`, `counter` and `Counter::first` are small enough to ship for
/// inlining; `Counter::sum_to` loops, yet ships with its impl.
const DEP: &str = r#"
< struct Counter
    < start: I64
< Counter

impl Counter
    @first: I64
    @first = -> @start
    @sum_to: I64 -> I64
    @sum_to = n ->
        mut total: I64 = 0
        mut i = @start
        while ~I64Lt i, n
            total = ~IntWrappingAdd total, i
            i = ~IntWrappingAdd i, (1 as I64)
        total

double: I64 -> I64
< double = x -> ~IntWrappingAdd x, x
< double
counter: I64 -> Counter
< counter = start -> Counter
    start: start
< counter
"#;

fn interface_function_ships(products: &CompilerProducts, name: &str) -> bool {
    products
        .interface
        .functions
        .values()
        .find(|function| function.name.rsplit("::").next() == Some(name))
        .unwrap_or_else(|| panic!("{name} interface"))
        .compiled_downstream
}

fn interface_method_ships(products: &CompilerProducts, name: &str) -> bool {
    products
        .interface
        .impls
        .values()
        .find_map(|imp| imp.methods.get(name))
        .unwrap_or_else(|| panic!("{name} method interface"))
        .compiled_downstream
}

#[test]
fn test_small_bodies_ship_for_consumers_to_inline() {
    let temp_dir = temp_test_dir("inline_bodies");
    let _cleanup = TestDirCleanup(temp_dir.clone());
    let dep_dir = temp_dir.join("dep");
    let dep_artifact = temp_dir.join("dep.rkca");
    write_crate(&dep_dir, "dep", "", DEP);
    build_product_artifact(&dep_dir, "dep", &dep_artifact, true, true);

    let products = CompilerProducts::read_artifact_from_path(&dep_artifact).unwrap();
    assert!(interface_function_ships(&products, "double"));
    assert!(interface_method_ships(&products, "first"));
    assert!(!interface_method_ships(&products, "sum_to"));
    delete_crate_source_files(&dep_dir);

    // A library compiling the shipped impl keeps its copies of `sum_to` and
    // `first` internal instead of exporting definitions it does not own.
    let mid_dir = temp_dir.join("mid");
    let mid_artifact = temp_dir.join("mid.rkca");
    write_crate(
        &mid_dir,
        "mid",
        "",
        r#"
> dep::counter
> dep::double

total: I64 -> I64
< total = n -> (counter 1).sum_to (double n)
< total
first_of: I64 -> I64
< first_of = n -> (counter n).first!
< first_of
"#,
    );
    build_product_artifact_with_extern_artifacts(
        &mid_dir,
        "mid",
        &mid_artifact,
        true,
        true,
        vec![("dep".to_string(), dep_artifact.clone())],
    );
    delete_crate_source_files(&mid_dir);

    let exit_code = write_and_run_artifact_app_with_options(
        r#"
> mid::total
> mid::first_of

main = -> ~IntWrappingAdd (total 5), (first_of 3)
"#,
        vec![
            ("dep".to_string(), dep_artifact),
            ("mid".to_string(), mid_artifact),
        ],
        None,
        true,
        true,
    );
    // 1 + 2 + ... + 9, plus 3.
    assert_eq!(exit_code, 48);
}
