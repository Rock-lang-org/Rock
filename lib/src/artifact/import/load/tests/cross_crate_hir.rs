//! Decodes and remaps every body of in-memory products at once, as loading did
//! before bodies were decoded on first use. Tests use it to check the body
//! validation and remapping rules on decoded fixtures.

use std::collections::{BTreeMap, HashMap};

use super::super::body_validation::{
    interface_method_ids, validate_function_body_entry, validate_impl_body_entry,
    validate_product_body_keys,
};
use super::super::child_location_validator::ProductChildLocationValidator;
use super::super::dependency_definitions::ProductDependencyDefinitions;
use super::super::id_remap::{remap_function_id, remap_impl_ids, remap_trait_ids};
use super::super::method_authority::validate_product_method_authority_maps;
use super::super::nominal_validator::ProductNominalTypeValidator;
use super::super::ProductIdentityRemap;
use crate::artifact::{CompilerProducts, ProductDefId, ProductTraitInterface};
use crate::crate_system::tests::decoded_bodies::ArtifactCrossCrateHir;
use crate::crate_system::CrateContext;

pub(super) fn validate_product_body_rows_have_interface(
    products: &CompilerProducts,
) -> Result<(), String> {
    validate_product_body_keys(
        products,
        products.bodies.functions.keys().copied(),
        products.bodies.generic_impls.keys().copied(),
    )?;
    for (id, body) in &products.bodies.functions {
        validate_function_body_entry(*id, body)?;
    }
    for (id, imp) in &products.bodies.generic_impls {
        if let Some(interface_impl) = products.interface.impls.get(id) {
            validate_impl_body_entry(*id, imp, &interface_method_ids(interface_impl))?;
        }
    }
    Ok(())
}

pub(super) fn trait_with_default_bodies_from_interface(
    trait_id: ProductDefId,
    trait_def: &ProductTraitInterface,
    products: &CompilerProducts,
) -> Result<Option<crate::hir::AcceptedHirTrait>, String> {
    if trait_def.methods.is_empty() {
        return Ok(None);
    }

    let mut methods = HashMap::new();
    for (name, method) in &trait_def.methods {
        let method_id = ProductDefId::from(method.id);
        let Some(body) = products.bodies.trait_default_methods.get(&method_id) else {
            return Err(format!(
                "Product artifact trait {} default method '{}' has no serialized body",
                trait_id.local_id.0, name
            ));
        };
        methods.insert(name.clone(), body.clone());
    }

    Ok(Some(crate::hir::HirTraitFor::<crate::hir::AcceptedHir> {
        id: trait_def.id,
        name: trait_def.name.clone(),
        generic_params: trait_def.generic_params.clone(),
        target: trait_def.target.clone(),
        predicates: trait_def.predicates.clone(),
        associated_types: trait_def.associated_types.clone(),
        methods,
        signatures: trait_def.signatures.clone(),
    }))
}

pub(super) fn cross_crate_hir_from_products(
    products: &CompilerProducts,
    crate_name: &str,
    remap: &ProductIdentityRemap,
    ctx: &CrateContext,
) -> Result<ArtifactCrossCrateHir, String> {
    let dependencies = ProductDependencyDefinitions::from_context(ctx, remap);
    validate_product_body_rows_have_interface(products)?;
    validate_product_method_authority_maps(products, &dependencies)?;

    let validator = ProductChildLocationValidator::from_products_with_context(products, remap, ctx);
    let type_validator =
        ProductNominalTypeValidator::from_products_with_dependencies(products, remap, dependencies);

    let generic_functions = products
        .bodies
        .functions
        .iter()
        .map(|(id, function)| {
            remap_function_id(function.clone(), *id, remap, &validator, &type_validator)
                .map(|function| (function.id, function))
        })
        .collect::<Result<BTreeMap<_, _>, _>>()?;

    let mut traits_with_defaults = BTreeMap::new();
    for (id, trait_def) in &products.interface.traits {
        let Some(trait_def) = trait_with_default_bodies_from_interface(*id, trait_def, products)?
        else {
            continue;
        };
        let trait_def = remap_trait_ids(trait_def, *id, remap, &validator, &type_validator)?;
        traits_with_defaults.insert(trait_def.id, trait_def);
    }

    let generic_impls = products
        .bodies
        .generic_impls
        .iter()
        .map(|(id, imp)| {
            remap_impl_ids(
                imp.clone(),
                *id,
                crate_name,
                remap,
                &validator,
                &type_validator,
            )
        })
        .collect::<Result<Vec<_>, _>>()?;

    Ok(ArtifactCrossCrateHir {
        generic_functions,
        traits_with_defaults,
        generic_impls,
    })
}
