mod body_remap;
mod body_validation;
mod child_location_validator;
mod dependency_definitions;
mod encoded_bodies;
mod extern_crate_record;
mod generic_remap;
mod id_remap;
mod method_authority;
mod nominal_checks;
mod nominal_validator;
mod object_link;
mod prelude_exports;
mod product_names;
mod product_validation;
mod products_to_interface;
mod target_remap;

use std::collections::BTreeMap;
use std::path::PathBuf;

use crate::crate_system::CrateContext;
use crate::ids::{CrateId, DefId, LocalDefId};
use crate::artifact::{
    CompilerProducts, PortableProductArtifact, ProductArtifactHeader, ProductCrateId, ProductDefId,
};
use extern_crate_record::{extern_crate_from_products, intern_loaded_extern_crate_types};

#[derive(Debug, Clone)]
pub(super) struct ProductIdentityRemap {
    local_crate: ProductCrateId,
    crate_ids: BTreeMap<ProductCrateId, CrateId>,
}

impl ProductIdentityRemap {
    pub(super) fn from_products(
        ctx: &CrateContext,
        products: &CompilerProducts,
    ) -> Result<(Self, crate::crate_system::StagedProductCrateIds), String> {
        let local_crate = products.identity_table.local_crate.ok_or_else(|| {
            format!(
                "Product artifact for crate '{}' has no local product crate ID",
                products.crate_identity.name
            )
        })?;

        let mut staged_ids = ctx.stage_product_crate_ids();
        let mut crate_ids = BTreeMap::new();
        crate_ids.insert(
            local_crate,
            staged_ids.resolve_or_allocate(ctx, &products.crate_identity),
        );

        for (product_crate_id, identity) in &products.identity_table.dependencies {
            if *product_crate_id == local_crate {
                return Err(format!(
                    "Product artifact for crate '{}' maps dependency '{}' to local product crate ID {}",
                    products.crate_identity.name,
                    identity.name,
                    product_crate_id.0
                ));
            }

            if let Some(loaded_identity) = staged_ids.find_by_name(ctx, &identity.name) {
                if loaded_identity != identity {
                    return Err(format!(
                        "Product artifact dependency identity mismatch for crate '{}': artifact expects {:?}, loaded {:?}",
                        identity.name, identity, loaded_identity
                    ));
                }
            }

            crate_ids.insert(
                *product_crate_id,
                staged_ids.resolve_or_allocate(ctx, identity),
            );
        }

        Ok((
            Self {
                local_crate,
                crate_ids,
            },
            staged_ids,
        ))
    }

    pub(super) fn def_id(&self, id: ProductDefId) -> Result<DefId, String> {
        let Some(crate_id) = self.crate_ids.get(&id.crate_id).copied() else {
            return Err(format!(
                "Product artifact references unmapped product DefId {}::{}",
                id.crate_id.0, id.local_id.0
            ));
        };

        Ok(DefId::new(crate_id, LocalDefId(id.local_id.0)))
    }
}

impl CrateContext {
    #[cfg(test)]
    pub fn load_product_artifact_from_path(
        &mut self,
        artifact_path: PathBuf,
    ) -> Result<(), String> {
        let mut context = crate::type_context::TypeContext::new();
        self.load_product_artifact_from_path_with_type_context(artifact_path, &mut context)
    }

    #[cfg(test)]
    pub(crate) fn load_product_artifact_from_path_with_type_context(
        &mut self,
        artifact_path: PathBuf,
        context: &mut crate::type_context::TypeContext,
    ) -> Result<(), String> {
        let (header, mut file) =
            ProductArtifactHeader::read_open_from_path_bounded(&artifact_path)?;
        self.load_product_artifact_from_open_file_inner(
            None,
            artifact_path,
            &header,
            &mut file,
            Some(context),
        )
    }

    pub fn load_product_artifact_from_path_as(
        &mut self,
        expected_name: &str,
        artifact_path: PathBuf,
    ) -> Result<(), String> {
        let mut context = crate::type_context::TypeContext::new();
        let (header, mut file) =
            ProductArtifactHeader::read_open_from_path_bounded(&artifact_path)?;
        self.load_product_artifact_from_open_file_inner(
            Some(expected_name),
            artifact_path,
            &header,
            &mut file,
            Some(&mut context),
        )
    }

    #[cfg(test)]
    pub(crate) fn load_product_artifact_from_header_as_with_type_context(
        &mut self,
        expected_name: &str,
        artifact_path: PathBuf,
        header: &ProductArtifactHeader,
        context: Option<&mut crate::type_context::TypeContext>,
    ) -> Result<(), String> {
        let portable =
            PortableProductArtifact::read_payload_from_path_bounded(&artifact_path, header)?;
        self.load_portable_product_artifact_inner(
            Some(expected_name),
            artifact_path,
            portable,
            context,
        )
    }

    pub(crate) fn load_product_artifact_from_open_file_as_with_type_context(
        &mut self,
        expected_name: &str,
        artifact_path: PathBuf,
        header: &ProductArtifactHeader,
        file: &mut std::fs::File,
        context: Option<&mut crate::type_context::TypeContext>,
    ) -> Result<(), String> {
        self.load_product_artifact_from_open_file_inner(
            Some(expected_name),
            artifact_path,
            header,
            file,
            context,
        )
    }

    fn load_product_artifact_from_open_file_inner(
        &mut self,
        expected_name: Option<&str>,
        artifact_path: PathBuf,
        header: &ProductArtifactHeader,
        file: &mut std::fs::File,
        context: Option<&mut crate::type_context::TypeContext>,
    ) -> Result<(), String> {
        let mut timer = crate::timing::PhaseTimer::from_env();
        let portable = PortableProductArtifact::read_payload_from_open_file(file, header)?;
        timer.lap("extern/decode");
        self.load_portable_product_artifact_with_timer(
            expected_name,
            artifact_path,
            portable,
            context,
            &mut timer,
        )
    }

    #[cfg(test)]
    fn load_portable_product_artifact_inner(
        &mut self,
        expected_name: Option<&str>,
        artifact_path: PathBuf,
        portable: PortableProductArtifact,
        context: Option<&mut crate::type_context::TypeContext>,
    ) -> Result<(), String> {
        let mut timer = crate::timing::PhaseTimer::from_env();
        self.load_portable_product_artifact_with_timer(
            expected_name,
            artifact_path,
            portable,
            context,
            &mut timer,
        )
    }

    fn load_portable_product_artifact_with_timer(
        &mut self,
        expected_name: Option<&str>,
        artifact_path: PathBuf,
        portable: PortableProductArtifact,
        context: Option<&mut crate::type_context::TypeContext>,
        timer: &mut crate::timing::PhaseTimer,
    ) -> Result<(), String> {
        let (products, encoded_bodies) = portable.into_products_keeping_bodies_encoded()?;
        timer.lap("extern/products");
        if let Some(expected_name) = expected_name {
            let crate_name = &products.crate_identity.name;
            if crate_name != expected_name {
                return Err(format!(
                    "Product artifact {} declares crate '{}', but --extern-artifact used name '{}'",
                    artifact_path.display(),
                    crate_name,
                    expected_name
                ));
            }
        }

        // Stage only newly minted crate-ID mappings so rollback on error never
        // clones previously loaded ExternCrateRecords.
        let (remap, staged_ids) = ProductIdentityRemap::from_products(self, &products)?;
        let extern_record =
            extern_crate_from_products(products, encoded_bodies, &artifact_path, &remap, self)?;
        timer.lap("extern/remap");
        let mut staged_context = context.as_deref().cloned();
        intern_loaded_extern_crate_types(&extern_record, staged_context.as_mut())?;
        timer.lap("extern/intern");
        self.add_extern_crate(extern_record)?;
        staged_ids.commit(self);
        if let (Some(context), Some(staged)) = (context, staged_context) {
            *context = staged;
        }
        timer.lap("extern/register");

        Ok(())
    }
}

#[cfg(test)]
mod tests;
