use std::collections::BTreeMap;

#[cfg(test)]
use super::body_validation::trait_with_default_bodies_from_interface;
use super::body_validation::{
    take_trait_with_default_bodies_from_interface, validate_product_body_rows_have_interface,
};
use super::child_location_validator::ProductChildLocationValidator;
use super::dependency_definitions::ProductDependencyDefinitions;
use super::id_remap::{
    remap_enum_interface_id, remap_extern_interface_id, remap_function_id,
    remap_function_interface_id, remap_impl_ids, remap_impl_interface_ids,
    remap_struct_interface_id, remap_trait_ids, remap_trait_interface_ids,
    remap_type_alias_interface_id,
};
use super::method_authority::validate_product_method_authority_maps;
use super::nominal_validator::ProductNominalTypeValidator;
use super::prelude_exports::{
    append_interface_prelude_exports, prelude_exports_from_identity_table,
};
use super::product_names::{
    product_def_id_to_existing_def_id, product_display_name, qualify_product_name,
    CanonicalBindings,
};
use super::ProductIdentityRemap;
use crate::artifact::import::{ArtifactCrateInterface, ArtifactExport};
use crate::artifact::{CompilerProducts, ProductDefId};
use crate::collect::resolver::ResolverTables;
use crate::crate_system::CrateContext;
use crate::ids::DefId;

pub(super) struct RemappedOwnedProducts {
    pub(super) interface: ArtifactCrateInterface,
    pub(super) resolver: ResolverTables,
    pub(super) cross_crate_hir: crate::artifact::ArtifactCrossCrateHir,
    pub(super) prelude_export_ids: BTreeMap<String, ArtifactExport>,
    pub(super) proc_macros: Vec<crate::macro_expansion::proc_macro::ProcMacroArtifact>,
    pub(super) macros: Vec<crate::artifact::ProductMacroExport>,
    pub(super) prelude_macros: BTreeMap<String, String>,
}

/// Remaps and validates an owned `CompilerProducts` payload in one pass, moving
/// interface items and HIR bodies without extra clones and sharing validators.
pub(super) fn remap_owned_products(
    mut products: CompilerProducts,
    crate_name: &str,
    remap: &ProductIdentityRemap,
    ctx: &CrateContext,
    language_items: &crate::hir::HirLanguageItems,
) -> Result<RemappedOwnedProducts, String> {
    validate_product_body_rows_have_interface(&products)?;
    let dependencies = ProductDependencyDefinitions::from_context(ctx, remap);
    validate_product_method_authority_maps(&products, &dependencies)?;

    let bindings = CanonicalBindings::new(&products);
    let resolver =
        resolver_from_products_with_bindings(&products, &bindings, crate_name, remap, ctx)?;
    let mut prelude_export_ids = prelude_exports_from_identity_table(&products, remap, crate_name)?;
    let child_validator =
        ProductChildLocationValidator::from_products_with_context(&products, remap, ctx);
    let type_validator = ProductNominalTypeValidator::from_products_with_dependencies(
        &products,
        remap,
        dependencies,
    );

    let (canonical_names, root_export_ids) =
        interface_names_from_products(&products, &bindings, crate_name, remap, ctx)?;

    let mut raw_trait_default_methods = std::mem::take(&mut products.bodies.trait_default_methods);
    let mut traits_with_defaults = BTreeMap::new();
    for (id, trait_def) in &products.interface.traits {
        let Some(trait_def) = take_trait_with_default_bodies_from_interface(
            *id,
            trait_def,
            &mut raw_trait_default_methods,
        )?
        else {
            continue;
        };
        let trait_def = remap_trait_ids(trait_def, *id, remap, &child_validator, &type_validator)?;
        traits_with_defaults.insert(trait_def.id, trait_def);
    }

    let CompilerProducts {
        interface: raw_interface,
        bodies: raw_bodies,
        infix_precedence,
        proc_macros,
        ..
    } = products;

    let crate::artifact::ProductInterface {
        functions: raw_functions,
        structs: raw_structs,
        enums: raw_enums,
        type_aliases: raw_type_aliases,
        traits: raw_traits,
        impls: raw_impls,
        externs: raw_externs,
        effective_trait_methods: raw_effective_trait_methods,
        macros,
        prelude_macros,
        ..
    } = raw_interface;

    let interface = build_remapped_interface(
        root_export_ids,
        canonical_names,
        raw_functions,
        raw_structs,
        raw_enums,
        raw_type_aliases,
        raw_traits,
        raw_impls,
        raw_externs,
        raw_effective_trait_methods,
        infix_precedence,
        remap,
        &type_validator,
        ctx,
        language_items,
    )?;

    append_interface_prelude_exports(
        &mut prelude_export_ids,
        &interface,
        &format!("{crate_name}::prelude"),
    )?;

    let generic_functions = raw_bodies
        .functions
        .into_iter()
        .map(|(id, function)| {
            remap_function_id(function, id, remap, &child_validator, &type_validator)
                .map(|function| (function.id, function))
        })
        .collect::<Result<BTreeMap<_, _>, _>>()?;

    let generic_impls = raw_bodies
        .generic_impls
        .into_iter()
        .map(|(id, imp)| {
            remap_impl_ids(
                imp,
                id,
                crate_name,
                remap,
                &child_validator,
                &type_validator,
            )
        })
        .collect::<Result<Vec<_>, _>>()?;

    let cross_crate_hir = crate::artifact::ArtifactCrossCrateHir {
        generic_functions,
        traits_with_defaults,
        generic_impls,
    };

    Ok(RemappedOwnedProducts {
        interface,
        resolver,
        cross_crate_hir,
        prelude_export_ids,
        proc_macros,
        macros,
        prelude_macros,
    })
}

fn interface_names_from_products(
    products: &CompilerProducts,
    bindings: &CanonicalBindings,
    crate_name: &str,
    remap: &ProductIdentityRemap,
    ctx: &CrateContext,
) -> Result<(BTreeMap<DefId, String>, BTreeMap<String, ArtifactExport>), String> {
    let mut canonical_names = BTreeMap::new();
    for (id, name) in &products.identity_table.display_names {
        if let Some(def_id) = product_def_id_to_existing_def_id(bindings, remap, *id)? {
            canonical_names.insert(def_id, qualify_product_name(crate_name, name));
        }
    }

    let mut root_export_ids = BTreeMap::new();
    for (alias, id) in &products.identity_table.export_names {
        let display_name = product_display_name(products, *id).ok_or_else(|| {
            format!(
                "Product artifact root export '{}' has no display name or canonical DefId",
                alias
            )
        })?;
        let def_id = product_def_id_to_existing_def_id(bindings, remap, *id)?.ok_or_else(|| {
            format!(
                "Product artifact root export '{}' has no canonical DefId",
                alias
            )
        })?;
        let source = qualify_product_name(crate_name, &display_name);
        root_export_ids.insert(alias.clone(), ArtifactExport { source, id: def_id });
    }
    for (alias, (id, variant)) in &products.identity_table.variant_export_names {
        let def_id = remap.def_id(*id)?;
        let enumeration = products
            .interface
            .enums
            .get(id)
            .map(|enm| {
                enm.variants
                    .iter()
                    .any(|candidate| candidate.name == *variant)
            })
            .or_else(|| {
                ctx.extern_crates().find_map(|dep| {
                    dep.metadata().interface().enums.get(&def_id).map(|enm| {
                        enm.variants
                            .iter()
                            .any(|candidate| candidate.name == *variant)
                    })
                })
            });
        if enumeration != Some(true) {
            return Err(format!(
                "Product artifact variant export '{alias}' has no matching enum variant"
            ));
        }
        let owner = canonical_names
            .get(&def_id)
            .cloned()
            .or_else(|| {
                ctx.extern_crates().find_map(|dep| {
                    dep.metadata()
                        .resolver()
                        .canonical_name(def_id)
                        .map(str::to_string)
                })
            })
            .ok_or_else(|| format!("Product artifact variant export '{alias}' has no enum name"))?;
        root_export_ids.insert(
            alias.clone(),
            ArtifactExport {
                source: format!("{owner}::{variant}"),
                id: def_id,
            },
        );
    }

    Ok((canonical_names, root_export_ids))
}

#[allow(clippy::too_many_arguments)]
fn build_remapped_interface(
    root_export_ids: BTreeMap<String, ArtifactExport>,
    canonical_names: BTreeMap<DefId, String>,
    raw_functions: BTreeMap<ProductDefId, crate::artifact::ProductFunctionInterface>,
    raw_structs: BTreeMap<ProductDefId, crate::artifact::ProductStructInterface>,
    raw_enums: BTreeMap<ProductDefId, crate::artifact::ProductEnumInterface>,
    raw_type_aliases: BTreeMap<ProductDefId, crate::artifact::ProductTypeAliasInterface>,
    raw_traits: BTreeMap<ProductDefId, crate::artifact::ProductTraitInterface>,
    raw_impls: BTreeMap<ProductDefId, crate::artifact::ProductImplInterface>,
    raw_externs: BTreeMap<ProductDefId, crate::artifact::ProductExternInterface>,
    raw_effective_trait_methods: BTreeMap<(ProductDefId, ProductDefId), ProductDefId>,
    infix_precedence: BTreeMap<String, crate::artifact::ProductInfixOperator>,
    remap: &ProductIdentityRemap,
    type_validator: &ProductNominalTypeValidator,
    ctx: &CrateContext,
    language_items: &crate::hir::HirLanguageItems,
) -> Result<ArtifactCrateInterface, String> {
    let functions = raw_functions
        .into_iter()
        .map(|(id, function)| {
            remap_function_interface_id(function, id, remap, type_validator)
                .map(|function| (function.id, function))
        })
        .collect::<Result<BTreeMap<_, _>, _>>()?;

    let structs = raw_structs
        .into_iter()
        .map(|(id, value)| {
            remap_struct_interface_id(value, id, remap, type_validator)
                .map(|value| (value.id, value))
        })
        .collect::<Result<BTreeMap<_, _>, _>>()?;

    let enums = raw_enums
        .into_iter()
        .map(|(id, value)| {
            remap_enum_interface_id(value, id, remap, type_validator).map(|value| (value.id, value))
        })
        .collect::<Result<BTreeMap<_, _>, _>>()?;

    let type_aliases = raw_type_aliases
        .into_iter()
        .map(|(id, value)| {
            remap_type_alias_interface_id(value, id, remap, type_validator)
                .map(|value| (value.id, value))
        })
        .collect::<Result<BTreeMap<_, _>, _>>()?;

    let traits = raw_traits
        .into_iter()
        .map(|(id, value)| {
            remap_trait_interface_ids(value, id, remap, type_validator)
                .map(|value| (value.id, value))
        })
        .collect::<Result<BTreeMap<_, _>, _>>()?;
    let supertrait_errors = crate::types::validate_supertrait_graph(
        traits
            .values()
            .map(|trait_def| {
                (
                    trait_def.id,
                    trait_def.name.as_str(),
                    trait_def.predicates.as_slice(),
                )
            })
            .chain(ctx.extern_crates().flat_map(|dependency| {
                dependency
                    .metadata()
                    .interface()
                    .traits
                    .values()
                    .map(|trait_def| {
                        (
                            trait_def.id,
                            trait_def.name.as_str(),
                            trait_def.predicates.as_slice(),
                        )
                    })
            })),
    );
    if !supertrait_errors.is_empty() {
        return Err(supertrait_errors.join("\n"));
    }

    let impls = raw_impls
        .into_iter()
        .map(|(id, value)| remap_impl_interface_ids(value, id, remap, type_validator))
        .map(|result| result.map(|value| (value.id, value)))
        .collect::<Result<BTreeMap<_, _>, _>>()?;

    let externs = raw_externs
        .into_iter()
        .map(|(id, value)| remap_extern_interface_id(value, id, remap, type_validator))
        .map(|result| result.map(|value| (value.id, value)))
        .collect::<Result<BTreeMap<_, _>, _>>()?;

    let effective_trait_methods = raw_effective_trait_methods
        .into_iter()
        .map(|((impl_id, member_id), method_id)| {
            Ok((
                (remap.def_id(impl_id)?, remap.def_id(member_id)?),
                remap.def_id(method_id)?,
            ))
        })
        .collect::<Result<BTreeMap<_, _>, String>>()?;

    let interface = ArtifactCrateInterface {
        root_export_ids,
        canonical_names,
        functions,
        structs,
        enums,
        type_aliases,
        traits,
        impls,
        externs,
        effective_trait_methods,
        infix_precedence,
    };

    // Standalone validated artifacts were coherence-checked at build time;
    // re-check coherence only when combining with already-loaded extern crates.
    if ctx.extern_crates().next().is_some() {
        let mut coherence_traits = interface
            .trait_items()
            .into_iter()
            .map(|(_, trait_def)| trait_def)
            .collect::<Vec<_>>();
        let mut coherence_impls = interface.impl_items();
        let mut coherence_structs = interface
            .struct_items()
            .into_iter()
            .map(|(_, structure)| structure)
            .collect::<Vec<_>>();
        let mut coherence_enums = interface
            .enum_items()
            .into_iter()
            .map(|(_, enumeration)| enumeration)
            .collect::<Vec<_>>();
        let mut coherence_aliases = interface
            .type_alias_items()
            .into_iter()
            .map(|(_, alias)| alias)
            .collect::<Vec<_>>();
        for dependency in ctx.extern_crates() {
            let dependency = dependency.metadata().interface();
            coherence_traits.extend(
                dependency
                    .trait_items()
                    .into_iter()
                    .map(|(_, trait_def)| trait_def),
            );
            coherence_impls.extend(dependency.impl_items());
            coherence_structs.extend(
                dependency
                    .struct_items()
                    .into_iter()
                    .map(|(_, structure)| structure),
            );
            coherence_enums.extend(
                dependency
                    .enum_items()
                    .into_iter()
                    .map(|(_, enumeration)| enumeration),
            );
            coherence_aliases.extend(
                dependency
                    .type_alias_items()
                    .into_iter()
                    .map(|(_, alias)| alias),
            );
        }
        let coherence_errors = crate::selection::coherence::validate_coherence(
            coherence_traits.iter(),
            coherence_impls.iter(),
            coherence_structs.iter(),
            coherence_enums.iter(),
            coherence_aliases.iter(),
            language_items
                .sized
                .as_ref()
                .map(|items| items.trait_id)
                .or_else(|| {
                    ctx.extern_crates().find_map(|dependency| {
                        dependency
                            .metadata()
                            .language_items()
                            .sized
                            .as_ref()
                            .map(|items| items.trait_id)
                    })
                }),
        );
        if !coherence_errors.is_empty() {
            return Err(coherence_errors.join("\n"));
        }
    }

    Ok(interface)
}

#[cfg(test)]
pub(super) fn interface_from_products(
    products: &CompilerProducts,
    crate_name: &str,
    remap: &ProductIdentityRemap,
    ctx: &CrateContext,
    language_items: &crate::hir::HirLanguageItems,
) -> Result<ArtifactCrateInterface, String> {
    let type_validator =
        ProductNominalTypeValidator::from_products_with_context(products, remap, ctx);
    let bindings = CanonicalBindings::new(products);
    let (canonical_names, root_export_ids) =
        interface_names_from_products(products, &bindings, crate_name, remap, ctx)?;
    build_remapped_interface(
        root_export_ids,
        canonical_names,
        products.interface.functions.clone(),
        products.interface.structs.clone(),
        products.interface.enums.clone(),
        products.interface.type_aliases.clone(),
        products.interface.traits.clone(),
        products.interface.impls.clone(),
        products.interface.externs.clone(),
        products.interface.effective_trait_methods.clone(),
        products.infix_precedence.clone(),
        remap,
        &type_validator,
        ctx,
        language_items,
    )
}

#[cfg(test)]
pub(super) fn resolver_from_products(
    products: &CompilerProducts,
    crate_name: &str,
    remap: &ProductIdentityRemap,
    ctx: &CrateContext,
) -> Result<ResolverTables, String> {
    let bindings = CanonicalBindings::new(products);
    resolver_from_products_with_bindings(products, &bindings, crate_name, remap, ctx)
}

fn resolver_from_products_with_bindings(
    products: &CompilerProducts,
    bindings: &CanonicalBindings,
    crate_name: &str,
    remap: &ProductIdentityRemap,
    ctx: &CrateContext,
) -> Result<ResolverTables, String> {
    let mut resolver = ResolverTables::default();
    for (id, name) in &products.identity_table.display_names {
        if let Some(def_id) = product_def_id_to_existing_def_id(&bindings, remap, *id)? {
            let source = qualify_product_name(crate_name, name);
            resolver.item_paths.insert(source.clone(), def_id);
            resolver.item_names_by_id.insert(def_id, source);
        }
    }
    for (alias, id) in &products.identity_table.export_names {
        if let Some(def_id) = product_def_id_to_existing_def_id(&bindings, remap, *id)? {
            resolver.export_aliases.insert(alias.clone(), def_id);
        }
    }
    for (alias, id) in &products.identity_table.import_alias_names {
        if let Some(def_id) = product_def_id_to_alias_def_id(products, &bindings, remap, *id)? {
            if let Some(source) = canonical_alias_source(&resolver, ctx, def_id) {
                resolver.insert_import_alias_with_name(alias.clone(), source, def_id);
            }
        }
    }
    for (alias, (id, variant)) in &products.identity_table.variant_export_names {
        resolver.variant_exports.insert(
            qualify_product_name(crate_name, alias),
            crate::collect::resolver::VariantAlias {
                enum_id: remap.def_id(*id)?,
                variant: variant.clone(),
                fallback: false,
            },
        );
    }
    for (alias, id) in &products.identity_table.module_alias_names {
        if let Some(def_id) = product_def_id_to_alias_def_id(products, &bindings, remap, *id)? {
            if let Some(source) = canonical_alias_source(&resolver, ctx, def_id) {
                resolver.insert_module_alias_with_name(alias.clone(), source, def_id);
            }
        }
    }

    Ok(resolver)
}

fn product_def_id_to_alias_def_id(
    products: &CompilerProducts,
    bindings: &CanonicalBindings,
    remap: &ProductIdentityRemap,
    id: ProductDefId,
) -> Result<Option<DefId>, String> {
    if bindings.contains(id) || products.identity_table.local_crate != Some(id.crate_id) {
        Ok(Some(remap.def_id(id)?))
    } else {
        Ok(None)
    }
}

fn canonical_alias_source(
    resolver: &ResolverTables,
    ctx: &CrateContext,
    def_id: DefId,
) -> Option<String> {
    resolver
        .canonical_name(def_id)
        .map(str::to_string)
        .or_else(|| {
            ctx.extern_crates().find_map(|dep| {
                (dep.crate_id() == def_id.crate_id)
                    .then(|| dep.metadata().resolver().canonical_name(def_id))
                    .flatten()
                    .map(str::to_string)
            })
        })
}

#[cfg(test)]
pub(super) fn cross_crate_hir_from_products(
    products: &CompilerProducts,
    crate_name: &str,
    remap: &ProductIdentityRemap,
    ctx: &CrateContext,
) -> Result<crate::artifact::ArtifactCrossCrateHir, String> {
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
        .map(|(id, function)| (*id, function.clone()))
        .map(|(id, function)| {
            remap_function_id(function, id, remap, &validator, &type_validator)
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

    Ok(crate::artifact::ArtifactCrossCrateHir {
        generic_functions,
        traits_with_defaults,
        generic_impls,
    })
}
