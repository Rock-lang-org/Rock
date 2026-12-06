mod crate_declarations;
mod declarations;
mod imports;
mod member_ids;
mod nominal_fields;
mod ordering;
mod path_qualification;
mod qualified_declarations;
mod trait_identities;

use crate::ast;
use crate::collect::context::{collect_exports, CollectContext, LocalCollection};
use crate::collect::CollectedIdEnvironment;
use crate::ids::{DefId, ModuleId};
use nominal_fields::PendingNominalFields;
use std::collections::BTreeMap;

pub(crate) struct LocalCollector {
    context: CollectContext,
    id_environment: CollectedIdEnvironment,
    pending_nominal_fields: BTreeMap<DefId, PendingNominalFields>,
}

impl LocalCollector {
    pub(crate) fn new_with_id_environment(
        context: CollectContext,
        id_environment: CollectedIdEnvironment,
    ) -> Self {
        Self {
            context,
            id_environment,
            pending_nominal_fields: BTreeMap::new(),
        }
    }

    pub fn collect_local_declarations(&mut self, module: &ast::Module, root_module_id: ModuleId) {
        self.predeclare_nominal_identities(module, root_module_id, None);
        self.predeclare_export_aliases(module, None, false);
        let root_exports = match self.context.current_crate_name.clone() {
            Some(crate_name) => self
                .context
                .expand_glob_exports_with_prefix(&crate_name, collect_exports(module)),
            None => self.context.expand_glob_exports(collect_exports(module)),
        };
        self.register_export_aliases("", &root_exports);
        if let Some(crate_name) = self.context.current_crate_name.clone() {
            self.predeclare_source_backed_trait_identities(
                module,
                root_module_id,
                &crate_name,
                &root_exports,
                crate_name == "std",
            );
        }

        self.collect_declarations(module, root_module_id, &root_exports);
    }

    pub(crate) fn finish(
        mut self,
        item_index: &crate::collect::item_index::ItemIndex,
        root_module_id: crate::ids::ModuleId,
        current_crate_name: Option<&str>,
    ) -> LocalCollection {
        self.complete_nominal_fields();
        self.context.bind_deferred_imports();
        // Struct-valued consts need the fields completed above.
        self.context.evaluate_remaining_consts();
        self.context.report_const_variant_conflicts();
        self.context
            .into_local_collection(item_index, root_module_id, current_crate_name)
    }
}

#[cfg(test)]
mod tests;
