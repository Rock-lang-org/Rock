//! Loading keeps the shipped function and impl bodies of an artifact encoded.
//! A body is decoded, checked against its interface row and remapped to this
//! compilation's IDs the first time a compilation asks for it, with the same
//! checks loading used to run on every body up front.

use std::collections::BTreeMap;

use super::body_validation::{validate_function_body_entry, validate_impl_body_entry};
use super::child_location_validator::ProductChildLocationValidator;
use super::id_remap::{remap_function_id, remap_impl_ids};
use super::nominal_validator::ProductNominalTypeValidator;
use super::ProductIdentityRemap;
use crate::artifact::type_table::EncodedProductBodies;
use crate::artifact::ProductDefId;
use crate::crate_system::ExternBodySource;
use crate::hir::{AcceptedHirFunction, AcceptedHirImpl};
use crate::ids::DefId;

#[derive(Debug)]
pub(super) struct ArtifactBodySource {
    pub(super) crate_name: String,
    pub(super) encoded: EncodedProductBodies,
    /// This compilation's ID of each body, back to its artifact ID.
    pub(super) product_ids: BTreeMap<DefId, ProductDefId>,
    /// Method name to method ID of each shipped impl's interface row.
    pub(super) impl_method_ids: BTreeMap<ProductDefId, BTreeMap<String, ProductDefId>>,
    pub(super) remap: ProductIdentityRemap,
    pub(super) child_validator: ProductChildLocationValidator,
    pub(super) type_validator: ProductNominalTypeValidator,
}

impl ArtifactBodySource {
    fn product_id(&self, id: DefId) -> Result<ProductDefId, String> {
        self.product_ids
            .get(&id)
            .copied()
            .ok_or_else(|| format!("no shipped body for {id:?}"))
    }
}

impl ExternBodySource for ArtifactBodySource {
    fn decode_function(&self, id: DefId) -> Result<AcceptedHirFunction, String> {
        let product_id = self.product_id(id)?;
        let function = self.encoded.decode_function(product_id)?;
        validate_function_body_entry(product_id, &function)?;
        remap_function_id(
            function,
            product_id,
            &self.remap,
            &self.child_validator,
            &self.type_validator,
        )
    }

    fn decode_impl(&self, id: DefId) -> Result<AcceptedHirImpl, String> {
        let product_id = self.product_id(id)?;
        let imp = self.encoded.decode_impl(product_id)?;
        let interface_methods = self.impl_method_ids.get(&product_id).ok_or_else(|| {
            format!(
                "Product artifact generic impl body {} has no interface declaration",
                product_id.local_id.0
            )
        })?;
        validate_impl_body_entry(product_id, &imp, interface_methods)?;
        remap_impl_ids(
            imp,
            product_id,
            &self.crate_name,
            &self.remap,
            &self.child_validator,
            &self.type_validator,
        )
    }
}
