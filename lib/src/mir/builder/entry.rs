use std::cell::RefCell;
use std::collections::{HashMap, HashSet};

use crate::ids::{DefId, InstanceId};
use crate::source_map::SemanticSourceMap;
use crate::type_context::TypeContext;
use crate::types::Type;

use crate::mir::{
    MirFunctionId, MirInstanceBodies, MirInstanceBody, MirOwnershipMetadata, MirProgram,
};

use super::*;

impl<'a> MirBuilder<'a> {
    pub fn new(program: &'a HirProgram, type_context: &'a RefCell<TypeContext>) -> Self {
        Self::from_shared(
            program,
            type_context,
            Rc::new(Self::program_method_def_ids(program)),
            Rc::new(CopyOracle::new(program)),
        )
    }

    pub(super) fn program_method_def_ids(program: &HirProgram) -> HashSet<DefId> {
        program.indexes.methods_by_id.keys().copied().collect()
    }

    /// Builds with per-program tables computed once by the caller; the other
    /// shared tables start empty.
    pub(super) fn from_shared(
        program: &'a HirProgram,
        type_context: &'a RefCell<TypeContext>,
        method_def_ids: Rc<HashSet<DefId>>,
        copy_oracle: Rc<CopyOracle<'a, AcceptedHir>>,
    ) -> Self {
        Self {
            diagnostics: Default::default(),
            program,
            type_context,
            blocks: Vec::new(),
            locals: Vec::new(),
            current_block: None,
            var_map: HashMap::new(),
            loop_stack: Vec::new(),
            scope_locals: Vec::new(),
            drops: DropState::default(),
            closures: ClosureState::default(),
            current_function_id: None,
            current_function_name: None,
            callable_instances_by_def_id: Rc::default(),
            method_def_ids,
            method_instance_receiver_modes: Rc::default(),
            direct_drop_types: Rc::default(),
            ownership: MirOwnershipMetadata::default(),
            source_map: None,
            current_source_owner: None,
            copy_oracle,
            polymorphic_mode: false,
            copy_generic_params: Default::default(),
        }
    }

    /// A fresh builder for a nested body of the same program, sharing this
    /// builder's per-program tables and mode.
    pub(super) fn child_builder(&self) -> Self {
        let mut builder = Self::from_shared(
            self.program,
            self.type_context,
            Rc::clone(&self.method_def_ids),
            Rc::clone(&self.copy_oracle),
        );
        builder.callable_instances_by_def_id = Rc::clone(&self.callable_instances_by_def_id);
        builder.method_instance_receiver_modes = Rc::clone(&self.method_instance_receiver_modes);
        builder.direct_drop_types = Rc::clone(&self.direct_drop_types);
        builder.source_map = self.source_map;
        builder.polymorphic_mode = self.polymorphic_mode;
        builder.copy_generic_params = self.copy_generic_params.clone();
        builder
    }

    pub(super) fn with_source_map(mut self, source_map: &'a SemanticSourceMap) -> Self {
        self.source_map = Some(source_map);
        self
    }

    #[cfg(test)]
    pub fn build(program: &HirProgram) -> Result<MirProgram, crate::diagnostic::Diagnostics> {
        let mut functions = std::collections::BTreeMap::new();
        let mut initial_type_context = TypeContext::new();
        let _ = crate::type_context::collect_hir_type_ids(program, &mut initial_type_context);
        let type_context = RefCell::new(initial_type_context);

        for (id, name, func) in program.functions_by_id() {
            let mut builder = MirBuilder::new(program, &type_context);
            let mir_id = MirFunctionId::Function(id);
            let mir_func =
                builder.build_function(mir_id.clone(), name, func, false, Some(id), None)?;
            functions.insert(mir_id, mir_func);
            for nested in builder.closures.take_nested() {
                functions.insert(nested.id.clone(), nested);
            }
        }

        Self::populate_array_tail_helpers(program, &type_context, &HashSet::new(), &mut functions)?;
        let type_context = type_context.into_inner();
        let mut backend_contract = crate::mir::MirBackendContract::default();
        Self::populate_backend_contract_function_bodies(
            &mut backend_contract,
            &functions,
            &type_context,
        );
        Self::populate_backend_contract_copy_types(
            &mut backend_contract,
            &CopyOracle::new(program),
            &type_context,
        );
        Self::populate_backend_contract_runtime_requirements(&mut backend_contract, &functions);

        Ok(MirProgram {
            functions,
            type_context,
            backend_contract,
        })
    }

    /// Lowers all current-crate functions and methods directly from accepted HIR
    /// into polymorphic MIR so borrow checking runs before pruning and
    /// monomorphization, even for uninstantiated generic library items.
    pub fn build_polymorphic_for_borrowck(
        program: &HirProgram,
        root_crate_id: crate::ids::CrateId,
        source_map: Option<&SemanticSourceMap>,
        initial_type_context: Option<&TypeContext>,
    ) -> Result<MirProgram, crate::diagnostic::Diagnostics> {
        let mut functions = std::collections::BTreeMap::new();
        let mut backend_contract = crate::mir::MirBackendContract::default();
        let initial_type_context = match initial_type_context {
            Some(tc) => tc.clone(),
            None => {
                let mut tc = TypeContext::new();
                let _ = crate::type_context::collect_hir_type_ids(program, &mut tc);
                tc
            }
        };
        let type_context = RefCell::new(initial_type_context);
        let copy_oracle = Rc::new(CopyOracle::new(program));
        let method_def_ids = Rc::new(Self::program_method_def_ids(program));
        let drop_trait_id = program
            .language_items
            .drop
            .as_ref()
            .map(|drop| drop.trait_id);

        let mut build_item = |id: DefId,
                              name: &str,
                              func: &HirFunction,
                              impl_bounds: Option<&crate::hir::HirGenericBounds>,
                              skip_self_cleanup: bool|
         -> Result<(), crate::diagnostic::Diagnostics> {
            let mir_id = MirFunctionId::Function(id);
            if functions.contains_key(&mir_id) {
                return Ok(());
            }
            let copy_generics = crate::infer::solve::collect_copy_generic_params(
                program,
                impl_bounds,
                &func.generic_bounds,
            );
            let mut builder = MirBuilder::from_shared(
                program,
                &type_context,
                Rc::clone(&method_def_ids),
                Rc::clone(&copy_oracle),
            );
            builder.source_map = source_map;
            builder.polymorphic_mode = true;
            builder.copy_generic_params = copy_generics.clone();
            let mir_func = builder.build_function(
                mir_id.clone(),
                name,
                func,
                skip_self_cleanup,
                Some(id),
                None,
            )?;
            let nested_closures = builder.closures.take_nested();
            {
                let tc_borrow = type_context.borrow();
                Self::record_polymorphic_copy_info(
                    &mut backend_contract,
                    &copy_oracle,
                    &tc_borrow,
                    &copy_generics,
                    &mir_func,
                );
                for nested in &nested_closures {
                    Self::record_polymorphic_copy_info(
                        &mut backend_contract,
                        &copy_oracle,
                        &tc_borrow,
                        &copy_generics,
                        nested,
                    );
                }
            }
            functions.insert(mir_id, mir_func);
            for nested in nested_closures {
                functions.insert(nested.id.clone(), nested);
            }
            Ok(())
        };

        for (id, name, func) in program.functions_by_id() {
            if id.crate_id != root_crate_id {
                continue;
            }
            build_item(id, name, func, None, false)?;
        }
        for imp in program.impls.values() {
            if imp.id.crate_id != root_crate_id {
                continue;
            }
            let is_drop_impl = drop_trait_id.is_some_and(|drop_id| imp.trait_id == Some(drop_id));
            for method in imp.methods.values() {
                build_item(
                    method.id,
                    &method.name,
                    method,
                    Some(&imp.bounds),
                    is_drop_impl,
                )?;
            }
        }
        for trt in program.traits.values() {
            if trt.id.crate_id != root_crate_id {
                continue;
            }
            let mut trait_bounds = crate::hir::HirGenericBounds::new();
            trait_bounds.predicates.clone_from(&trt.predicates);
            for method in trt.methods.values() {
                build_item(method.id, &method.name, method, Some(&trait_bounds), false)?;
            }
        }

        // Only the contract parts borrow checking reads: layouts, Copy facts and
        // projection outputs. Callables and function bodies matter only to
        // codegen, which never sees this throwaway MIR.
        Self::populate_backend_contract_nominal_layouts(
            &mut backend_contract,
            program,
            &mut type_context.borrow_mut(),
        );
        Self::populate_backend_contract_copy_types(
            &mut backend_contract,
            &copy_oracle,
            &type_context.borrow(),
        );
        Self::populate_backend_contract_projection_outputs(
            &mut backend_contract,
            program,
            &functions,
            &mut type_context.borrow_mut(),
        );
        if let Some(drop_id) = drop_trait_id {
            let drop_impls: Vec<_> = program
                .impls
                .values()
                .filter(|imp| imp.trait_id == Some(drop_id))
                .collect();
            let context = type_context.borrow();
            for id in context.type_ids() {
                let ty = context.type_for(id);
                if matches!(ty, Type::Struct { .. } | Type::Enum { .. })
                    && drop_impls.iter().any(|imp| {
                        crate::selection::impl_receiver_pattern_substitution(
                            imp,
                            &ty,
                            program.impls.values(),
                        )
                        .is_some()
                    })
                {
                    backend_contract.polymorphic_direct_drop_types.insert(id);
                }
            }
        }

        Ok(MirProgram {
            functions,
            type_context: type_context.into_inner(),
            backend_contract,
        })
    }

    fn record_polymorphic_copy_info(
        contract: &mut crate::mir::MirBackendContract,
        copy_oracle: &CopyOracle<'_, AcceptedHir>,
        type_context: &TypeContext,
        copy_generics: &std::collections::BTreeSet<crate::types::GenericParamId>,
        function: &crate::mir::MirFunction,
    ) {
        if !copy_generics.is_empty() {
            contract
                .polymorphic_copy_generics
                .insert(function.id.clone(), copy_generics.clone());
        }
        for decl in &function.local_decls {
            let ty = type_context.type_for(decl.ty);
            if !ty.is_copy() && copy_oracle.is_copy_with_assumptions(&ty, copy_generics) {
                contract
                    .polymorphic_copy_types
                    .entry(function.id.clone())
                    .or_default()
                    .insert(decl.ty);
            }
        }
    }

    #[cfg(test)]
    pub fn build_monomorphized(
        program: &crate::mono::MonomorphizedProgram,
    ) -> Result<MirProgram, crate::diagnostic::Diagnostics> {
        let mut program = program.clone();
        let bodies = Self::take_mir_instance_bodies(&mut program)?;
        Self::build_monomorphized_with_instance_bodies(&program, &bodies)
    }

    pub fn take_mir_instance_bodies(
        program: &mut crate::mono::MonomorphizedProgram,
    ) -> Result<MirInstanceBodies, crate::diagnostic::Diagnostics> {
        let type_context = RefCell::new(program.type_context.clone());
        let callable_instances_by_def_id = Self::callable_instances_by_def_id_for_program(program);
        let callable_instances_by_def_id = Rc::new(callable_instances_by_def_id);
        let mut method_def_ids = Self::program_method_def_ids(&program.program);
        method_def_ids.extend(program.instances.values().filter_map(
            |record| match record.origin {
                crate::mono::InstanceOrigin::ImplMethod { method, .. }
                | crate::mono::InstanceOrigin::TraitDefault { method, .. } => Some(method),
                crate::mono::InstanceOrigin::Function(_) => None,
            },
        ));
        let method_def_ids = Rc::new(method_def_ids);
        let method_instance_receiver_modes =
            Rc::new(Self::method_instance_receiver_modes_for_program(
                &program.instances,
                &program.pre_mir_instance_bodies,
            ));
        let direct_drop_types = Rc::new(Self::direct_drop_types_for_program(program));
        let copy_oracle = Rc::new(CopyOracle::new(&program.program));
        let mut bodies = MirInstanceBodies::new();
        for record in program.instances.values() {
            if record.provided_by_object {
                continue;
            }
            let Some(body) = program.pre_mir_instance_bodies.get(record.id) else {
                continue;
            };

            let mut builder = MirBuilder::from_shared(
                &program.program,
                &type_context,
                Rc::clone(&method_def_ids),
                Rc::clone(&copy_oracle),
            )
            .with_source_map(&program.source_map);
            builder.callable_instances_by_def_id = Rc::clone(&callable_instances_by_def_id);
            builder.method_instance_receiver_modes = Rc::clone(&method_instance_receiver_modes);
            builder.direct_drop_types = Rc::clone(&direct_drop_types);
            let mir_id = MirFunctionId::Instance(record.id);
            let skip_self_cleanup = Self::instance_is_drop_method(program, record);
            let mir_func = builder.build_function(
                mir_id,
                &record.symbols.backend_symbol,
                body,
                skip_self_cleanup,
                Some(Self::instance_origin_callable_def_id(&record.origin)),
                None,
            )?;
            bodies.insert(
                record.id,
                MirInstanceBody {
                    function: mir_func,
                    is_method: body.is_method,
                },
            );
            for nested in builder.closures.take_nested() {
                bodies.push_nested(nested);
            }
        }

        // A failed build must not consume the input bodies: callers must never
        // be able to retry and silently omit the body that caused a diagnostic.
        for record in program.instances.values() {
            if !record.provided_by_object {
                program.pre_mir_instance_bodies.take(record.id);
            }
        }
        program.type_context = type_context.into_inner();
        Ok(bodies)
    }

    pub(super) fn instance_is_drop_method(
        program: &crate::mono::MonomorphizedProgram,
        record: &crate::mono::InstanceRecord,
    ) -> bool {
        program
            .generated_drop_instances
            .values()
            .any(|generated| generated.instance_id == record.id)
    }

    fn direct_drop_types_for_program(program: &crate::mono::MonomorphizedProgram) -> HashSet<Type> {
        program
            .generated_drop_instances
            .values()
            .map(|generated| program.type_context.type_for(generated.receiver_ty))
            .collect()
    }

    pub fn build_monomorphized_with_instance_bodies(
        program: &crate::mono::MonomorphizedProgram,
        bodies: &MirInstanceBodies,
    ) -> Result<MirProgram, crate::diagnostic::Diagnostics> {
        let mut functions = std::collections::BTreeMap::new();
        let type_context = RefCell::new(program.type_context.clone());

        for record in program.instances.values() {
            if record.provided_by_object {
                continue;
            }
            let Some(body) = bodies.get(record.id) else {
                continue;
            };
            functions.insert(body.function.id.clone(), body.function.clone());
        }
        for nested in bodies.nested_functions() {
            functions.insert(nested.id.clone(), nested.clone());
        }

        Self::populate_array_tail_helpers(
            &program.program,
            &type_context,
            &Self::direct_drop_types_for_program(program),
            &mut functions,
        )?;
        let mut backend_contract = Self::backend_contract_for_program(
            program,
            &functions,
            &mut type_context.borrow_mut(),
            bodies,
        );
        Self::populate_backend_contract_function_bodies(
            &mut backend_contract,
            &functions,
            &type_context.borrow(),
        );
        Self::populate_backend_contract_copy_types(
            &mut backend_contract,
            &CopyOracle::new(&program.program),
            &type_context.borrow(),
        );
        Self::populate_backend_contract_runtime_requirements(&mut backend_contract, &functions);

        Ok(MirProgram {
            functions,
            type_context: type_context.into_inner(),
            backend_contract,
        })
    }

    fn callable_instances_by_def_id_for_program(
        program: &crate::mono::MonomorphizedProgram,
    ) -> HashMap<DefId, InstanceId> {
        let mut instances = HashMap::new();

        for record in program.instances.values() {
            if !record.substitution.is_empty() {
                continue;
            }
            let crate::mono::InstanceOrigin::Function(def_id) = record.origin else {
                continue;
            };
            instances.insert(def_id, record.id);
        }

        instances
    }

    fn method_instance_receiver_modes_for_program(
        instances: &std::collections::BTreeMap<InstanceId, crate::mono::InstanceRecord>,
        pre_mir_bodies: &crate::mono::PreMirInstanceBodies,
    ) -> HashMap<InstanceId, Option<crate::types::ReceiverMode>> {
        instances
            .values()
            .filter_map(|record| match record.origin {
                crate::mono::InstanceOrigin::ImplMethod { .. }
                | crate::mono::InstanceOrigin::TraitDefault { .. } => pre_mir_bodies
                    .get(record.id)
                    .or(record.declared.as_ref())
                    .map(|function| (record.id, function.self_receiver)),
                crate::mono::InstanceOrigin::Function(_) => None,
            })
            .collect()
    }
}
