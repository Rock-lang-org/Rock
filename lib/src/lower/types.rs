//! Type lowering methods for Lowerer

use crate::ast;
use crate::hir::HirTrait;
use crate::type_lowering::{ResolvedNominalType, TypeLowerer, TypeLoweringContext};
use crate::type_services::kind::Kind;
use crate::types::Type;

use crate::lower::Lowerer;

impl TypeLoweringContext for Lowerer {
    fn constructor_params(
        &self,
        id: crate::ids::DefId,
    ) -> Option<Vec<crate::types::GenericParamDecl>> {
        self.items
            .structures()
            .find(|(_, item)| item.id == id)
            .map(|(_, item)| item.generic_params.clone())
            .or_else(|| {
                self.items
                    .enumerations()
                    .find(|(_, item)| item.id == id)
                    .map(|(_, item)| item.generic_params.clone())
            })
            .or_else(|| {
                self.items
                    .type_alias(id)
                    .map(|item| item.generic_params.clone())
            })
    }
    fn push_type_error(&mut self, message: String, span: crate::lexer::Span) {
        self.diagnostics.push(message, span);
    }

    fn fresh_type_hole(&mut self, span: crate::lexer::Span, kind: Kind) -> Option<Type> {
        Some(self.engine.fresh_type_var_at_kind(span, kind))
    }

    fn record_type_reference(
        &mut self,
        span: crate::lexer::Span,
        target: crate::source_map::SourceSymbol,
    ) {
        self.record_source_reference(span, target);
    }

    fn current_module_prefix(&self) -> Option<String> {
        Lowerer::current_module_prefix(self)
    }

    fn current_trait_name(&self) -> Option<String> {
        self.traversal.item_scope.trait_name().map(str::to_string)
    }

    fn resolve_nominal_type(&self, name: &str) -> Option<ResolvedNominalType> {
        crate::lower::resolution::LowerResolutionContext::new(self).resolve_nominal_type(name)
    }

    fn resolve_trait_type(&self, name: &str) -> Option<HirTrait> {
        crate::lower::resolution::LowerResolutionContext::new(self).resolve_trait_type(name)
    }

    fn resolve_type_alias(&self, name: &str) -> Option<crate::hir::HirTypeAlias> {
        let id =
            crate::lower::resolution::LowerResolutionContext::new(self).resolve_item_id(name)?;
        self.items.type_alias(id).cloned()
    }

    fn const_item_length(
        &mut self,
        name: &str,
        span: crate::lexer::Span,
    ) -> Option<crate::type_lowering::ConstLength> {
        let id = self.const_for_value_path(&[name.to_string()])?;
        self.record_source_reference(span.clone(), crate::source_map::SourceSymbol::Definition(id));
        if let Some(value) = self.env.consts.get(&id) {
            return Some(crate::collect::const_length(name, value));
        }
        self.env.const_length_uses.entry(id).or_insert(span);
        Some(crate::type_lowering::ConstLength::Const(id))
    }

    fn generic_type_for_name(&mut self, name: &str, span: crate::lexer::Span) -> Type {
        match self.current_generic_type_for_name(name, span.clone()) {
            Some(ty) => ty,
            None => {
                self.push_type_error(format!("unknown type '{name}'"), span);
                Type::Error
            }
        }
    }

    fn const_generic_for_name(
        &mut self,
        name: &str,
        span: crate::lexer::Span,
    ) -> Option<crate::types::GenericParamId> {
        if let Some(context) = self.traversal.body.context() {
            let id = context.generic_param_id(name)?;
            return (context.generic_param_kind(id) == Some(&Kind::Usize)).then_some(id);
        }
        match self.current_generic_type_for_name(name, span)? {
            Type::Generic(id) => Some(id),
            _ => None,
        }
    }

    fn populate_type_normalization_env(
        &self,
        env: &mut crate::type_services::normalize::TypeNormalizationEnv,
    ) {
        for (_, structure) in self.items.structures() {
            env.register_constructor(
                structure.id,
                crate::types::NominalTypeKind::Struct,
                crate::type_lowering::constructor_kind(&structure.generic_params),
            );
            for param in &structure.generic_params {
                env.register_generic_kind(param.id, param.kind.clone());
            }
        }
        for (_, enumeration) in self.items.enumerations() {
            env.register_constructor(
                enumeration.id,
                crate::types::NominalTypeKind::Enum,
                crate::type_lowering::constructor_kind(&enumeration.generic_params),
            );
            for param in &enumeration.generic_params {
                env.register_generic_kind(param.id, param.kind.clone());
            }
        }
        for (_, trait_def) in self.items.trait_defs() {
            for param in &trait_def.generic_params {
                env.register_generic_kind(param.id, param.kind.clone());
            }
            if let Some(target) = &trait_def.target {
                env.register_generic_kind(target.id, target.kind.clone());
            }
            for associated_type in &trait_def.associated_types {
                env.register_projection_kind(
                    crate::types::AssociatedTypeKey {
                        owner: trait_def.id,
                        assoc_type_id: associated_type.id,
                    },
                    associated_type.kind.clone(),
                );
            }
            for method in trait_def.methods.values() {
                for param in &method.generic_params {
                    env.register_generic_kind(param.id, param.kind.clone());
                }
            }
            for signature in trait_def.signatures.values() {
                for param in &signature.generic_params {
                    env.register_generic_kind(param.id, param.kind.clone());
                }
            }
        }
        if let Some(context) = self.traversal.body.context() {
            for (id, kind) in context.generic_param_kinds() {
                env.register_generic_kind(*id, kind.clone());
            }
        }
        for (_, function) in self.items.functions() {
            for param in &function.generic_params {
                env.register_generic_kind(param.id, param.kind.clone());
            }
        }
        for (_, signature) in self.items.function_sigs() {
            for param in &signature.generic_params {
                env.register_generic_kind(param.id, param.kind.clone());
            }
        }
        for (_, imp) in self.items.impl_defs() {
            if let (Some(trait_id), false) = (imp.trait_id, imp.associated_types.is_empty()) {
                env.register_projection_impl(
                    trait_id,
                    crate::type_services::projection::ProjectionImpl {
                        impl_id: imp.id,
                        receiver_pattern: imp.receiver_pattern.clone(),
                        trait_arg_types: imp.trait_arg_types.clone(),
                        associated_types: imp
                            .associated_types
                            .iter()
                            .map(|assoc| {
                                crate::type_services::projection::ProjectionAssociatedType {
                                    id: assoc.id,
                                    name: assoc.name.clone(),
                                    ty: assoc.ty.clone(),
                                }
                            })
                            .collect(),
                    },
                );
            }
            for param in imp.type_generics.iter().chain(&imp.trait_generics) {
                env.register_generic_kind(param.id, param.kind.clone());
            }
            for method in imp.methods.values() {
                for param in &method.generic_params {
                    env.register_generic_kind(param.id, param.kind.clone());
                }
            }
        }
        crate::type_lowering::register_type_aliases(
            env,
            self.items.type_aliases().map(|(_, alias)| alias),
        );
    }
}

impl Lowerer {
    pub(crate) fn refresh_inference_normalization_env(&mut self) {
        let mut env = crate::type_services::normalize::TypeNormalizationEnv::new();
        self.populate_type_normalization_env(&mut env);
        self.engine.set_normalization_env(env);
    }

    pub(crate) fn lower_parse_type(&mut self, parse_type: &ast::ParseType) -> Type {
        TypeLowerer::lower_parse_type(self, parse_type)
    }

    /// Lowers a local annotation, turning `_` placeholders into inference variables.
    pub(crate) fn lower_annotation_type(&mut self, parse_type: &ast::ParseType) -> Type {
        TypeLowerer::lower_annotation_type(self, parse_type)
    }
}

#[cfg(test)]
mod tests;
