use super::*;

#[test]
fn evaluated_consts_survive_removing_the_library_source() {
    let temp_dir = temp_test_dir("const_item_artifact");
    let _cleanup = TestDirCleanup(temp_dir.clone());
    let library = temp_dir.join("dep");
    let artifact = temp_dir.join("dep.rkca");
    let std = shared_std_product_artifact();
    write_crate(
        &library,
        "dep",
        "",
        r#"
const UNIT_SIZE: U64 = 2
< const CAPACITY: U64 = UNIT_SIZE * 3

< struct Point
    < x: I64

< const START: Point = Point
    x: 7
"#,
    );
    build_product_artifact_with_extern_artifacts(
        &library,
        "dep",
        &artifact,
        true,
        false,
        vec![("std".to_string(), std.clone())],
    );
    delete_crate_source_files(&library);
    assert_eq!(
        write_and_run_artifact_app(
            r#"
> dep::CAPACITY
> dep::START

read: [I64; CAPACITY] -> I64
read = items -> items[0]

main = ->
    items = [START.x; CAPACITY]
    read items
"#,
            vec![("std".to_string(), std), ("dep".to_string(), artifact)],
        ),
        7
    );
}
