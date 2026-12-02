use std::collections::BTreeMap;

use crate::hir::AcceptedHirImpl as HirImpl;
use crate::macro_expansion::exports::macro_path_segments;
use crate::macro_expansion::proc_macro::ProcMacroArtifact;
use crate::macro_expansion::{MacroKey, MacroOrigin};

use super::{CrateContext, ExternCrateRecord, ExternCrateRef};

impl Default for CrateContext {
    fn default() -> Self {
        Self::new()
    }
}

pub(crate) struct StagedProductCrateIds {
    pending: BTreeMap<crate::artifact::ProductCrateIdentity, crate::ids::CrateId>,
    next_product_crate_id: u32,
}

impl StagedProductCrateIds {
    pub(crate) fn find_by_name<'a>(
        &'a self,
        ctx: &'a CrateContext,
        name: &str,
    ) -> Option<&'a crate::artifact::ProductCrateIdentity> {
        ctx.product_crate_ids
            .keys()
            .chain(self.pending.keys())
            .find(|loaded_identity| loaded_identity.name == name)
    }

    pub(crate) fn resolve_or_allocate(
        &mut self,
        ctx: &CrateContext,
        identity: &crate::artifact::ProductCrateIdentity,
    ) -> crate::ids::CrateId {
        if let Some(crate_id) = ctx
            .product_crate_ids
            .get(identity)
            .or_else(|| self.pending.get(identity))
            .copied()
        {
            return crate_id;
        }

        let crate_id = crate::ids::CrateId(self.next_product_crate_id);
        self.next_product_crate_id = self
            .next_product_crate_id
            .checked_add(1)
            .expect("consumer product crate ID generator exhausted u32 ID space");
        self.pending.insert(identity.clone(), crate_id);
        crate_id
    }

    pub(crate) fn commit(self, ctx: &mut CrateContext) {
        ctx.product_crate_ids.extend(self.pending);
        ctx.next_product_crate_id = self.next_product_crate_id;
    }
}

impl CrateContext {
    pub fn new() -> Self {
        Self {
            extern_crates: Default::default(),
            product_crate_ids: BTreeMap::new(),
            next_product_crate_id: 1,
        }
    }

    pub(crate) fn stage_product_crate_ids(&self) -> StagedProductCrateIds {
        StagedProductCrateIds {
            pending: BTreeMap::new(),
            next_product_crate_id: self.next_product_crate_id,
        }
    }

    #[cfg(test)]
    pub fn has_crate(&self, name: &str) -> bool {
        self.has_extern_crate(name)
    }

    pub(crate) fn add_extern_crate(&mut self, record: ExternCrateRecord) -> Result<(), String> {
        self.extern_crates.insert(record)
    }

    pub fn extern_crate(&self, name: &str) -> Option<ExternCrateRef<'_>> {
        self.extern_crates.iter().find(|dep| dep.name() == name)
    }

    pub(crate) fn extern_crates(&self) -> impl Iterator<Item = ExternCrateRef<'_>> + '_ {
        self.extern_crates.iter()
    }

    pub(crate) fn impl_body_provider(&self, imp: &HirImpl) -> Option<ExternCrateRef<'_>> {
        self.extern_crates().find(|dep| dep.provides_impl_body(imp))
    }

    pub(crate) fn proc_macro_artifacts(&self) -> impl Iterator<Item = &ProcMacroArtifact> + '_ {
        self.extern_crates()
            .flat_map(|dep| dep.metadata().proc_macros().iter())
    }

    /// Exported declarative macros of every dependency, keyed by dependency
    /// and crate-relative module path.
    pub(crate) fn dependency_macros(&self) -> Vec<(MacroKey, crate::ast::MacroDecl)> {
        self.extern_crates()
            .flat_map(|dep| {
                dep.metadata().macros().iter().map(move |export| {
                    (
                        MacroKey {
                            origin: MacroOrigin::Dependency(dep.name().to_string()),
                            path: macro_path_segments(&export.path),
                        },
                        export.decl.clone(),
                    )
                })
            })
            .collect()
    }

    /// Prelude macros of the dependency named `crate_name`, keyed by alias.
    pub(crate) fn prelude_macros(&self, crate_name: &str) -> Vec<(String, crate::ast::MacroDecl)> {
        self.extern_crates()
            .filter(|dep| dep.name() == crate_name)
            .flat_map(|dep| {
                let metadata = dep.metadata();
                metadata
                    .prelude_macros()
                    .iter()
                    .filter_map(|(alias, path)| {
                        metadata
                            .macros()
                            .iter()
                            .find(|export| &export.path == path)
                            .map(|export| (alias.clone(), export.decl.clone()))
                    })
            })
            .collect()
    }

    pub(crate) fn has_extern_crate(&self, name: &str) -> bool {
        self.extern_crates.contains_name(name)
    }

    pub(crate) fn dependency_link_inputs(&self) -> super::DependencyLinkInputs {
        self.extern_crates.link_inputs()
    }
}
