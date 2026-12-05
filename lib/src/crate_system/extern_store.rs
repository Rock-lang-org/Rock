use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::Arc;

use crate::artifact::import::{ArtifactCrateInterface, ArtifactExport};
use crate::artifact::ProductMacroExport;
use crate::collect::resolver::ResolverTables;
use crate::hir::{
    function_is_object_provided_candidate, function_requires_downstream_specialization,
    hir_function_is_codegen_concrete, AcceptedHirFunction as HirFunction,
    AcceptedHirImpl as HirImpl, AcceptedHirTrait as HirTrait, HirLanguageItems,
};
use crate::ids::{CrateId, DefId};
use crate::macro_expansion::proc_macro::ProcMacroArtifact;
use crate::types::Type;

#[derive(Debug, Clone)]
pub struct ExternCrateMetadata {
    interface: ArtifactCrateInterface,
    resolver: ResolverTables,
    prelude_export_ids: BTreeMap<String, ArtifactExport>,
    proc_macros: Vec<ProcMacroArtifact>,
    macros: Vec<ProductMacroExport>,
    prelude_macros: BTreeMap<String, String>,
    language_items: HirLanguageItems,
}

impl ExternCrateMetadata {
    pub(crate) fn new(
        interface: ArtifactCrateInterface,
        resolver: ResolverTables,
        prelude_export_ids: BTreeMap<String, ArtifactExport>,
    ) -> Self {
        Self {
            interface,
            resolver,
            prelude_export_ids,
            proc_macros: Vec::new(),
            macros: Vec::new(),
            prelude_macros: BTreeMap::new(),
            language_items: HirLanguageItems::default(),
        }
    }

    pub(crate) fn with_macros(
        mut self,
        macros: Vec<ProductMacroExport>,
        prelude_macros: BTreeMap<String, String>,
    ) -> Self {
        self.macros = macros;
        self.prelude_macros = prelude_macros;
        self
    }

    /// Exported declarative macros, with crate-relative paths.
    pub(crate) fn macros(&self) -> &[ProductMacroExport] {
        &self.macros
    }

    /// Prelude alias -> crate-relative path of an exported macro.
    pub(crate) fn prelude_macros(&self) -> &BTreeMap<String, String> {
        &self.prelude_macros
    }

    pub(crate) fn with_language_items(mut self, language_items: HirLanguageItems) -> Self {
        self.language_items = language_items;
        self
    }

    pub(crate) fn with_proc_macros(mut self, proc_macros: Vec<ProcMacroArtifact>) -> Self {
        self.proc_macros = proc_macros;
        self
    }

    pub fn interface(&self) -> &ArtifactCrateInterface {
        &self.interface
    }

    pub fn resolver(&self) -> &ResolverTables {
        &self.resolver
    }

    pub(crate) fn prelude_export_ids(&self) -> &BTreeMap<String, ArtifactExport> {
        &self.prelude_export_ids
    }

    pub(crate) fn proc_macros(&self) -> &[ProcMacroArtifact] {
        &self.proc_macros
    }

    pub fn language_items(&self) -> &HirLanguageItems {
        &self.language_items
    }
}

#[derive(Debug, Clone, Default)]
pub(crate) struct ExternCrateBodies {
    providers: ExternBodyProviders,
}

/// Decodes the shipped bodies of a loaded artifact. Loading keeps them encoded
/// and each body is decoded, validated and remapped the first time a
/// compilation asks for it.
pub(crate) trait ExternBodySource: std::fmt::Debug + Send + Sync {
    fn decode_function(&self, id: DefId) -> Result<HirFunction, String>;
    fn decode_impl(&self, id: DefId) -> Result<HirImpl, String>;
}

/// A shipped body: filled on first use, or up front for bodies already decoded.
#[derive(Debug, Clone)]
struct BodyCell<T>(std::sync::OnceLock<Result<T, String>>);

impl<T> Default for BodyCell<T> {
    fn default() -> Self {
        Self(std::sync::OnceLock::new())
    }
}

impl<T> BodyCell<T> {
    fn get_or_decode(&self, decode: impl FnOnce() -> Result<T, String>) -> Result<&T, String> {
        self.0.get_or_init(decode).as_ref().map_err(Clone::clone)
    }
}

#[derive(Debug, Clone, Default)]
pub struct ExternBodyProviders {
    generic_functions_by_id: BTreeMap<DefId, BodyCell<HirFunction>>,
    traits_with_defaults_by_id: BTreeMap<DefId, HirTrait>,
    generic_impls_by_id: BTreeMap<DefId, BodyCell<HirImpl>>,
    source: Option<Arc<dyn ExternBodySource>>,
}

impl ExternCrateBodies {
    /// Bodies decoded from `source` on first use. Trait default bodies are
    /// small and always decoded up front.
    pub(crate) fn encoded(
        function_ids: impl IntoIterator<Item = DefId>,
        impl_ids: impl IntoIterator<Item = DefId>,
        traits_with_defaults: BTreeMap<DefId, HirTrait>,
        source: Arc<dyn ExternBodySource>,
    ) -> Self {
        Self {
            providers: ExternBodyProviders {
                generic_functions_by_id: function_ids
                    .into_iter()
                    .map(|id| (id, BodyCell::default()))
                    .collect(),
                traits_with_defaults_by_id: traits_with_defaults,
                generic_impls_by_id: impl_ids
                    .into_iter()
                    .map(|id| (id, BodyCell::default()))
                    .collect(),
                source: Some(source),
            },
        }
    }

    pub(crate) fn providers(&self) -> &ExternBodyProviders {
        &self.providers
    }
}

impl ExternBodyProviders {
    fn source(&self) -> Result<&dyn ExternBodySource, String> {
        self.source
            .as_deref()
            .ok_or_else(|| "shipped body was neither decoded nor encoded".to_string())
    }

    /// Whether the crate ships this function's body, without decoding it.
    pub(crate) fn has_generic_function(&self, id: DefId) -> bool {
        self.generic_functions_by_id.contains_key(&id)
    }

    pub(crate) fn generic_function_ids(&self) -> impl Iterator<Item = DefId> + '_ {
        self.generic_functions_by_id.keys().copied()
    }

    /// The shipped body of a function, decoded on first use. `None` when the
    /// crate ships no body for it, or when the body fails to decode: that
    /// failure is kept and reported through `decode_errors`.
    pub(crate) fn generic_function(&self, id: DefId) -> Option<&HirFunction> {
        self.try_generic_function(id)?.ok()
    }

    fn try_generic_function(&self, id: DefId) -> Option<Result<&HirFunction, String>> {
        let cell = self.generic_functions_by_id.get(&id)?;
        Some(cell.get_or_decode(|| self.source()?.decode_function(id)))
    }

    pub fn traits_with_defaults(&self) -> &BTreeMap<DefId, HirTrait> {
        &self.traits_with_defaults_by_id
    }

    pub(crate) fn trait_with_defaults(&self, id: DefId) -> Option<&HirTrait> {
        self.traits_with_defaults_by_id.get(&id)
    }

    /// Whether the crate ships this impl's bodies, without decoding them.
    pub(crate) fn has_generic_impl(&self, id: DefId) -> bool {
        self.generic_impls_by_id.contains_key(&id)
    }

    pub(crate) fn generic_impl_ids(&self) -> impl Iterator<Item = DefId> + '_ {
        self.generic_impls_by_id.keys().copied()
    }

    /// The shipped impl with its method bodies, decoded on first use; `None`
    /// as for `generic_function`.
    pub(crate) fn generic_impl(&self, id: DefId) -> Option<&HirImpl> {
        self.try_generic_impl(id)?.ok()
    }

    fn try_generic_impl(&self, id: DefId) -> Option<Result<&HirImpl, String>> {
        let cell = self.generic_impls_by_id.get(&id)?;
        Some(cell.get_or_decode(|| self.source()?.decode_impl(id)))
    }

    /// Bodies that failed to decode so far, one message each.
    pub(crate) fn decode_errors(&self) -> Vec<String> {
        let function_errors = self
            .generic_functions_by_id
            .values()
            .filter_map(|cell| cell.0.get()?.as_ref().err().cloned());
        let impl_errors = self
            .generic_impls_by_id
            .values()
            .filter_map(|cell| cell.0.get()?.as_ref().err().cloned());
        function_errors.chain(impl_errors).collect()
    }

    /// Decodes every shipped function body.
    pub(crate) fn decoded_generic_functions(
        &self,
    ) -> Result<BTreeMap<DefId, &HirFunction>, String> {
        self.generic_function_ids()
            .map(|id| Ok((id, self.try_generic_function(id).expect("listed body")?)))
            .collect()
    }

    /// Decodes every shipped impl.
    pub(crate) fn decoded_generic_impls(&self) -> Result<BTreeMap<DefId, &HirImpl>, String> {
        self.generic_impl_ids()
            .map(|id| Ok((id, self.try_generic_impl(id).expect("listed body")?)))
            .collect()
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum ExternCrateLinkage {
    Object { object_path: PathBuf },
    MetadataOnly,
}

#[derive(Debug, Clone)]
pub struct ExternCrateLink {
    linkage: ExternCrateLinkage,
    backend_symbols: BTreeMap<DefId, String>,
}

impl ExternCrateLink {
    pub(crate) fn object(object_path: PathBuf, backend_symbols: BTreeMap<DefId, String>) -> Self {
        Self {
            linkage: ExternCrateLinkage::Object { object_path },
            backend_symbols,
        }
    }

    pub(crate) fn metadata_only(backend_symbols: BTreeMap<DefId, String>) -> Self {
        Self {
            linkage: ExternCrateLinkage::MetadataOnly,
            backend_symbols,
        }
    }

    pub(crate) fn is_object_backed(&self) -> bool {
        matches!(self.linkage, ExternCrateLinkage::Object { .. })
    }

    pub(crate) fn object_path(&self) -> Option<&PathBuf> {
        match &self.linkage {
            ExternCrateLinkage::Object { object_path } => Some(object_path),
            ExternCrateLinkage::MetadataOnly => None,
        }
    }

    pub fn backend_symbol(&self, id: DefId) -> Option<&str> {
        self.backend_symbols.get(&id).map(String::as_str)
    }

    fn has_backend_symbol(&self, id: DefId) -> bool {
        self.backend_symbols.contains_key(&id)
    }

    #[cfg(test)]
    pub(crate) fn concrete_impl_body_is_object_provided(&self, imp: &HirImpl) -> bool {
        self.is_object_backed()
            && impl_link_shape_is_codegen_concrete(imp)
            && imp.methods.values().all(|method| {
                function_is_object_provided_candidate(method) && self.has_backend_symbol(method.id)
            })
    }

    pub(crate) fn impl_method_body_is_object_provided(
        &self,
        imp: &HirImpl,
        method: &HirFunction,
    ) -> bool {
        self.is_object_backed()
            && impl_link_shape_is_codegen_concrete(imp)
            && function_is_object_provided_candidate(method)
            && self.has_backend_symbol(method.id)
    }
}

fn impl_link_shape_is_codegen_concrete(imp: &HirImpl) -> bool {
    imp.type_generics.is_empty()
        && match &imp.receiver_pattern {
            crate::hir::HirImplReceiverPattern::Exact(ty)
            | crate::hir::HirImplReceiverPattern::Constructor(ty) => type_is_codegen_concrete(ty),
            crate::hir::HirImplReceiverPattern::SliceFamily { element } => {
                type_is_codegen_concrete(element)
            }
        }
        && imp.trait_arg_types.iter().all(type_is_codegen_concrete)
        && imp
            .associated_types
            .iter()
            .all(|associated| type_is_codegen_concrete(&associated.ty))
}

fn type_is_codegen_concrete(ty: &Type) -> bool {
    crate::type_services::facts::TypeFacts::is_codegen_concrete(ty)
}

#[derive(Debug, Clone)]
pub(crate) struct ExternCrateRecord {
    crate_id: CrateId,
    name: String,
    metadata: ExternCrateMetadata,
    bodies: ExternCrateBodies,
    link: ExternCrateLink,
}

impl ExternCrateRecord {
    pub(crate) fn new(
        crate_id: CrateId,
        name: String,
        metadata: ExternCrateMetadata,
        bodies: ExternCrateBodies,
        link: ExternCrateLink,
    ) -> Self {
        Self {
            crate_id,
            name,
            metadata,
            bodies,
            link,
        }
    }

    pub(crate) fn crate_id(&self) -> CrateId {
        self.crate_id
    }

    pub(crate) fn name(&self) -> &str {
        &self.name
    }

    pub(crate) fn metadata(&self) -> &ExternCrateMetadata {
        &self.metadata
    }

    pub(crate) fn bodies(&self) -> &ExternCrateBodies {
        &self.bodies
    }

    pub(crate) fn link(&self) -> &ExternCrateLink {
        &self.link
    }

    pub(crate) fn crate_ref(&self) -> ExternCrateRef<'_> {
        ExternCrateRef::new(self)
    }
}

#[derive(Debug, Clone, Copy)]
pub struct ExternCrateRef<'a> {
    crate_id: CrateId,
    name: &'a str,
    record: &'a ExternCrateRecord,
}

impl<'a> ExternCrateRef<'a> {
    fn new(record: &'a ExternCrateRecord) -> Self {
        Self {
            crate_id: record.crate_id(),
            name: record.name(),
            record,
        }
    }

    pub fn crate_id(&self) -> CrateId {
        self.crate_id
    }

    pub fn name(&self) -> &'a str {
        self.name
    }

    pub fn metadata(&self) -> &'a ExternCrateMetadata {
        self.record.metadata()
    }

    pub fn root_exports(&self) -> &'a BTreeMap<String, ArtifactExport> {
        &self.record.metadata().interface().root_export_ids
    }

    pub fn prelude_exports(&self) -> &'a BTreeMap<String, ArtifactExport> {
        self.record.metadata().prelude_export_ids()
    }

    pub fn body_providers(&self) -> &'a ExternBodyProviders {
        self.record.bodies().providers()
    }

    pub fn link(&self) -> &'a ExternCrateLink {
        self.record.link()
    }

    pub(crate) fn imported_function_symbol(
        &self,
        _interface_name: &str,
        func: &HirFunction,
    ) -> Option<String> {
        if !self.record.link.is_object_backed()
            || function_requires_downstream_specialization(func)
            || !hir_function_is_codegen_concrete(func)
        {
            return None;
        }

        self.record.link.backend_symbol(func.id).map(str::to_string)
    }

    #[cfg(test)]
    pub(crate) fn provides_impl_body(&self, imp: &HirImpl) -> bool {
        self.record.metadata.interface().impls.contains_key(&imp.id)
            && self.record.link.concrete_impl_body_is_object_provided(imp)
    }

    pub(crate) fn provides_impl_method_body(&self, imp: &HirImpl, method: &HirFunction) -> bool {
        self.record.metadata.interface().impls.contains_key(&imp.id)
            && self
                .record
                .link
                .impl_method_body_is_object_provided(imp, method)
    }

    #[cfg(test)]
    pub(crate) fn provides_any_impl_method_body(&self, imp: &HirImpl) -> bool {
        imp.methods
            .values()
            .any(|method| self.provides_impl_method_body(imp, method))
    }

    pub(crate) fn imported_impl_method_symbol(
        &self,
        imp: &HirImpl,
        _method_name: &str,
        method: &HirFunction,
    ) -> Option<String> {
        if !self.provides_impl_method_body(imp, method) {
            return None;
        }

        self.record
            .link
            .backend_symbol(method.id)
            .map(str::to_string)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DependencyLinkInputs {
    pub object_crate_names: Vec<String>,
    pub object_paths: Vec<PathBuf>,
}

#[derive(Debug, Clone, Default)]
pub(crate) struct ExternCrateStore {
    records: BTreeMap<CrateId, Arc<ExternCrateRecord>>,
    names: BTreeMap<String, CrateId>,
}

impl ExternCrateStore {
    pub(crate) fn insert(&mut self, record: ExternCrateRecord) -> Result<(), String> {
        if self.records.contains_key(&record.crate_id()) {
            return Err(format!(
                "duplicate external crate id {} for '{}'",
                record.crate_id().0,
                record.name()
            ));
        }
        if self.names.contains_key(record.name()) {
            return Err(format!("duplicate external crate name '{}'", record.name()));
        }

        let crate_id = record.crate_id();
        let name = record.name().to_string();
        self.records.insert(crate_id, Arc::new(record));
        self.names.insert(name, crate_id);
        Ok(())
    }

    pub(crate) fn contains_name(&self, name: &str) -> bool {
        self.names.contains_key(name)
    }

    pub(crate) fn iter(&self) -> impl Iterator<Item = ExternCrateRef<'_>> + '_ {
        self.names
            .values()
            .filter_map(|crate_id| self.records.get(crate_id))
            .map(|record| ExternCrateRef::new(record.as_ref()))
    }

    pub(crate) fn iter_arcs(&self) -> impl Iterator<Item = Arc<ExternCrateRecord>> + '_ {
        self.names
            .values()
            .filter_map(|crate_id| self.records.get(crate_id))
            .cloned()
    }

    pub(crate) fn link_inputs(&self) -> DependencyLinkInputs {
        let mut object_crate_names = Vec::new();
        let mut object_paths = Vec::new();

        for dep in self.iter() {
            if let Some(path) = dep.link().object_path() {
                object_crate_names.push(dep.name().to_string());
                object_paths.push(path.clone());
            }
        }

        DependencyLinkInputs {
            object_crate_names,
            object_paths,
        }
    }
}

#[cfg(test)]
mod tests;
