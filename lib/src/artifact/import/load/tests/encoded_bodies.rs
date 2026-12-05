//! Shipped function bodies stay encoded at load and are decoded, checked and
//! remapped the first time they are requested.

use super::*;
use crate::artifact::ProductArtifactHeader;

/// An artifact shipping the generic function `dep::id`. With `body_id`
/// different from the function's ID the body is invalid, which only its
/// decoding can notice: the body and interface rows still agree by key.
fn artifact_with_generic_function(base: &std::path::Path, body_id: u32) -> PathBuf {
    let object_path = base.join("dep.o");
    fs::write(&object_path, []).unwrap();
    let product_id = product_def_id(0, 0);
    let function_id = product_hir_def_id(product_id);
    let mut function = test_function(function_id, "dep::id");
    function.generic_params.push(GenericParamDecl::type_param(
        GenericParamId {
            owner: function_id,
            index: 0,
        },
        "T",
    ));

    let mut identity_table = ProductIdentityTable::default();
    identity_table.local_crate = Some(ProductCrateId(0));
    identity_table
        .display_names
        .insert(product_id, "dep::id".to_string());
    let mut interface = ProductInterface::default();
    interface
        .functions
        .insert(product_id, ProductFunctionInterface::from(&function));
    let mut body = function;
    body.id = product_hir_def_id(product_def_id(0, body_id));
    let mut bodies = ProductBodies::default();
    bodies.functions.insert(product_id, body);
    let products = CompilerProducts {
        crate_identity: ProductCrateIdentity::local("dep".to_string()),
        identity_table,
        interface,
        bodies,
        link: ProductLinkData {
            object_path: Some(object_path),
            records: BTreeMap::new(),
        },
        dependencies: Vec::new(),
        source_fingerprint: ProductSourceFingerprint::default(),
        infix_precedence: Default::default(),
        proc_macros: Vec::new(),
    };
    let artifact_path = base.join("dep.rkca");
    products.write_artifact_to_path(&artifact_path).unwrap();
    artifact_path
}

/// Loads as compilations do: without a type context, which would intern, and
/// so decode, every body.
fn load_as_compilations_do(ctx: &mut CrateContext, artifact_path: PathBuf) -> Result<(), String> {
    let (header, mut file) = ProductArtifactHeader::read_open_from_path_bounded(&artifact_path)?;
    ctx.load_product_artifact_from_open_file_as_with_type_context(
        "dep",
        artifact_path,
        &header,
        &mut file,
        None,
    )
}

#[test]
fn load_keeps_function_bodies_encoded_until_first_use() {
    let (base, _cleanup) = temp_test_dir("encoded_body_until_first_use");
    let artifact_path = artifact_with_generic_function(&base, 9);

    let mut ctx = CrateContext::new();
    load_as_compilations_do(&mut ctx, artifact_path).expect("loading leaves bodies encoded");
    let providers = ctx.extern_crate("dep").unwrap().body_providers();
    let id = providers.generic_function_ids().next().unwrap();
    assert!(providers.has_generic_function(id));
    assert!(providers.decode_errors().is_empty());

    assert!(providers.generic_function(id).is_none());
    let errors = providers.decode_errors();
    assert_eq!(errors.len(), 1, "{errors:?}");
    assert!(
        errors[0].contains("function body") && errors[0].contains("embedded ID"),
        "unexpected error: {}",
        errors[0]
    );
}

#[test]
fn load_with_type_context_decodes_and_checks_every_body() {
    let (base, _cleanup) = temp_test_dir("encoded_body_type_context");
    let artifact_path = artifact_with_generic_function(&base, 9);

    let mut ctx = CrateContext::new();
    let err = ctx
        .load_product_artifact_from_path(artifact_path)
        .expect_err("interning every body decodes the invalid one");
    assert!(err.contains("embedded ID"), "unexpected error: {err}");
}

#[test]
fn encoded_function_body_decodes_remapped_on_first_use() {
    let (base, _cleanup) = temp_test_dir("encoded_body_remapped");
    let artifact_path = artifact_with_generic_function(&base, 0);

    let mut ctx = CrateContext::new();
    load_as_compilations_do(&mut ctx, artifact_path).unwrap();
    let dep = ctx.extern_crate("dep").unwrap();
    let providers = dep.body_providers();
    let id = providers.generic_function_ids().next().unwrap();
    assert_eq!(id.crate_id, dep.crate_id());

    let function = providers.generic_function(id).expect("valid body decodes");
    assert_eq!(function.id, id);
    assert_eq!(function.generic_params.len(), 1);
    assert_eq!(function.generic_params[0].id.owner, id);
    assert!(providers.decode_errors().is_empty());
}
