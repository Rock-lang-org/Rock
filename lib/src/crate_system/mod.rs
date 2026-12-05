//! Crate system for external crate loading and package management.

mod context;
mod extern_artifacts;
mod extern_store;

#[cfg(test)]
pub(crate) mod tests;

use std::collections::BTreeMap;

use crate::artifact::ProductCrateIdentity;

pub(crate) use context::StagedProductCrateIds;
pub use extern_artifacts::ExternArtifactCache;
pub(crate) use extern_artifacts::{load_extern_artifacts, validate_extern_artifact_names};

pub use extern_store::{
    DependencyLinkInputs, ExternBodyProviders, ExternCrateLink, ExternCrateMetadata, ExternCrateRef,
};
pub(crate) use extern_store::{
    ExternBodySource, ExternCrateBodies, ExternCrateRecord, ExternCrateStore,
};

/// Context for managing loaded external crate artifacts.
#[derive(Debug, Clone)]
pub struct CrateContext {
    extern_crates: ExternCrateStore,
    pub(crate) product_crate_ids: BTreeMap<ProductCrateIdentity, crate::ids::CrateId>,
    next_product_crate_id: u32,
}
