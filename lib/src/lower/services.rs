use std::collections::HashMap;
use std::ops::{Deref, DerefMut};

use crate::collect::resolver::ResolverTables;
use crate::infer::{constraints::ConstraintStore, InferenceEngine};
use crate::lower::diagnostics::LowerDiagnosticSink;
use crate::lower::items::LowerItems;
use crate::lower::module_context::{ModuleLoweringContext, ModuleSourceProvider};
use crate::lower::prelude::PreludeImports;
use crate::lower::scope::Scope;

pub(crate) struct LowerModuleService {
    context: ModuleLoweringContext,
    source_provider: ModuleSourceProvider,
}

impl LowerModuleService {
    pub(crate) fn new(context: ModuleLoweringContext) -> Self {
        Self {
            context,
            source_provider: ModuleSourceProvider::empty(),
        }
    }

    pub(crate) fn from_source_modules(
        source_modules: impl Into<crate::source_loader::SourceModuleSet>,
    ) -> Self {
        Self {
            context: ModuleLoweringContext::new(),
            source_provider: ModuleSourceProvider::new(source_modules),
        }
    }

    pub(crate) fn source_provider(&self) -> &ModuleSourceProvider {
        &self.source_provider
    }

    pub(crate) fn associate_current_crate_module_ids(
        &mut self,
        item_index: &crate::collect::item_index::ItemIndex,
    ) {
        self.context.associate_current_crate_module_ids(item_index);
    }

    pub(crate) fn current_module_prefix(&self) -> Option<String> {
        self.context.current_module_prefix(&self.source_provider)
    }

    pub(crate) fn source_module_for_qualified_name(
        &self,
        qualified_name: &str,
    ) -> Option<crate::ast::Module> {
        self.source_provider
            .source_module_for_qualified_name(&self.context, qualified_name)
    }

    pub(crate) fn source_module_for_path(
        &self,
        path: &std::path::Path,
    ) -> Option<crate::ast::Module> {
        self.source_provider.source_module_for_path(path)
    }

    pub(crate) fn source_path_for_module_name(
        &self,
        qualified_module_name: &str,
    ) -> Option<std::path::PathBuf> {
        self.context
            .source_path_for_module_name(&self.source_provider, qualified_module_name)
    }

    pub(crate) fn has_loaded_root_name(&self, root_name: &str) -> bool {
        self.source_provider.has_loaded_root_name(root_name)
    }

    pub(crate) fn source_root_path(&self, root_name: &str) -> Option<std::path::PathBuf> {
        self.source_provider.source_root_path(root_name)
    }
}

impl Deref for LowerModuleService {
    type Target = ModuleLoweringContext;

    fn deref(&self) -> &Self::Target {
        &self.context
    }
}

impl DerefMut for LowerModuleService {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.context
    }
}

pub(crate) struct LowererServices {
    pub(crate) engine: InferenceEngine,
    pub(crate) scope: Scope,
    pub(crate) items: LowerItems,
    pub(crate) diagnostics: LowerDiagnosticSink,
    pub(crate) modules: LowerModuleService,
    pub(crate) prelude: PreludeImports,
    pub(crate) resolver: ResolverTables,
    pub(crate) dependency_resolvers: HashMap<String, ResolverTables>,
    pub(crate) constraint_store: ConstraintStore,
}

impl LowererServices {
    pub(crate) fn new(inject_prelude: bool) -> Self {
        Self {
            engine: InferenceEngine::new(),
            scope: Scope::new(),
            items: LowerItems::new(),
            diagnostics: LowerDiagnosticSink::new(),
            modules: LowerModuleService::new(ModuleLoweringContext::new()),
            prelude: PreludeImports::new(inject_prelude),
            resolver: ResolverTables::default(),
            dependency_resolvers: HashMap::new(),
            constraint_store: ConstraintStore::new(),
        }
    }
}
