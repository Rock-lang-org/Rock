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

impl CrateContext {
    pub fn new() -> Self {
        Self {
            extern_crates: Default::default(),
            product_crate_ids: BTreeMap::new(),
            next_product_crate_id: 1,
        }
    }

    pub(crate) fn consumer_crate_id_for_product_identity(
        &mut self,
        identity: &crate::products::ProductCrateIdentity,
    ) -> crate::ids::CrateId {
        if let Some(crate_id) = self.product_crate_ids.get(identity).copied() {
            return crate_id;
        }

        let crate_id = crate::ids::CrateId(self.next_product_crate_id);
        self.next_product_crate_id = self
            .next_product_crate_id
            .checked_add(1)
            .expect("consumer product crate ID generator exhausted u32 ID space");
        self.product_crate_ids.insert(identity.clone(), crate_id);
        crate_id
    }

    #[cfg(test)]
    pub fn has_crate(&self, name: &str) -> bool {
        self.has_extern_crate(name)
    }

    pub(crate) fn add_extern_crate(&mut self, record: ExternCrateRecord) -> Result<(), String> {
        self.extern_crates.insert(record)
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

#[cfg(test)]
mod tests;
