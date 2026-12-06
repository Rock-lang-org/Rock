//! Instance and tuple lowering.

use crate::ast;
use crate::hir::*;
use crate::lower::{path_names, Lowerer};
use crate::types::{GenericParamId, Type};
use std::collections::HashMap;

impl Lowerer {
    pub(crate) fn lower_instance(&mut self, inst: &ast::Instance) -> HirExpr {
        let span = Self::full_path_span(&inst.name.path);
        if matches!(
            inst.name.path.as_slice(),
            [ast::IdentOrType::Type(ast::ParseType::Unit(_))]
        ) && inst.fields.is_empty()
        {
            return HirExpr {
                ty: Type::Unit,
                kind: HirExprKind::Unit,
                span,
            };
        }
        // A bare const generic name (`N: usize`) reads as an `I64` holding the concrete length.
        if let ([ast::IdentOrType::Type(ast::ParseType::Type(name))], true) =
            (inst.name.path.as_slice(), inst.fields.is_empty())
        {
            let const_param = self.traversal.body.context().and_then(|context| {
                let id = context.generic_param_id(&name.name)?;
                (context.generic_param_kind(id) == Some(&crate::type_services::kind::Kind::Usize))
                    .then_some(id)
            });
            if let Some(id) = const_param {
                return HirExpr {
                    ty: Type::I64,
                    kind: HirExprKind::ConstParam(id),
                    span,
                };
            }
        }
        let segments = path_names(&inst.name.path);
        // A SCREAMING_CASE name parses like a unit struct; it may be a const
        // (`EMPTY`, `limits::MAX_LEN`, `Meters::UNIT`, `T::MAX`), which is a
        // value path. Avoid intercepting qualified enum variants or unit
        // structs whose names happen to be SCREAMING_CASE.
        let is_qualified_const_candidate = segments.len() >= 2
            && segments
                .last()
                .is_some_and(|name| crate::parser::is_const_name(name))
            && crate::lower::resolution::LowerResolutionContext::new(self)
                .resolve_enum_variant_path(&segments)
                .is_none()
            && crate::lower::resolution::LowerResolutionContext::new(self)
                .resolve_struct_literal_path(&segments)
                .structure
                .is_none();
        if inst.fields.is_empty()
            && (self.const_for_value_path(&segments).is_some() || is_qualified_const_candidate)
        {
            // `Owner::NAME` may have parsed as one associated-type segment.
            let path = segments
                .iter()
                .map(|name| {
                    ast::IdentOrType::Type(ast::ParseType::Type(ast::ParseTypeInner {
                        name: name.clone(),
                        generics: Vec::new(),
                        span: span.clone(),
                    }))
                })
                .collect();
            return self.lower_identifier_path(&ast::IdentifierPath { path });
        }
        self.record_path_head_reference(&inst.name.path);

        let struct_resolution = crate::lower::resolution::LowerResolutionContext::new(self)
            .resolve_struct_literal_path(&segments);
        let type_name = struct_resolution.name;

        // Check for Enum::Variant pattern (2-segment path where first is an enum)
        if let Some(resolved) = crate::lower::resolution::LowerResolutionContext::new(self)
            .resolve_enum_variant_path(&segments)
        {
            let enum_info = resolved.owner;
            let variant = resolved.variant;
            self.record_source_reference(
                span.clone(),
                crate::source_map::SourceSymbol::Variant {
                    owner: enum_info.id,
                    variant: variant.id,
                },
            );
            let args: Vec<HirExpr> = match &variant.fields {
                HirVariantFields::Named(fields) => fields
                    .iter()
                    .filter_map(|field| {
                        inst.fields
                            .iter()
                            .find(|(ident, _)| ident.name == field.name)
                            .map(|(_, expr)| self.lower_expression(expr))
                    })
                    .collect(),
                _ => inst
                    .fields
                    .iter()
                    .map(|(_, expr)| self.lower_expression(expr))
                    .collect(),
            };
            if !inst.fields.is_empty() {
                let expected = variant.fields.arity();
                let supplied = if args.len() < expected {
                    args.len()
                } else {
                    inst.fields.len()
                };
                if supplied != expected {
                    return self.report_variant_arity(
                        &inst.name.path,
                        expected,
                        supplied,
                        span,
                        false,
                    );
                }
            }

            // Handle generic enum type params
            let type_args = if !enum_info.generic_params.is_empty() {
                // Create fresh type vars for each generic param
                let fresh = self
                    .engine
                    .fresh_generic_args(&enum_info.generic_params, &span);
                let type_var_mapping: HashMap<GenericParamId, Type> = enum_info
                    .generic_params
                    .iter()
                    .zip(fresh)
                    .map(|(param, ty)| (param.id, ty))
                    .collect();
                // Unify type vars with arg types based on variant field types
                match &variant.fields {
                    HirVariantFields::Positional(field_types) => {
                        for (arg, field_ty) in args.iter().zip(field_types.iter()) {
                            let expected = field_ty.substitute_generics(&type_var_mapping);
                            let _ = self.engine.unify(&arg.ty, &expected);
                        }
                    }
                    HirVariantFields::Named(fields) => {
                        for (arg, field) in args.iter().zip(fields.iter()) {
                            let expected = field.ty.substitute_generics(&type_var_mapping);
                            let _ = self.engine.unify(&arg.ty, &expected);
                        }
                    }
                    HirVariantFields::Unit => {}
                }
                // Resolve type vars to concrete types
                enum_info
                    .generic_params
                    .iter()
                    .map(|param| {
                        if let Some(tv) = type_var_mapping.get(&param.id) {
                            self.engine.resolve(tv)
                        } else {
                            Type::Error
                        }
                    })
                    .collect()
            } else {
                vec![]
            };

            return HirExpr {
                ty: Type::Enum {
                    id: enum_info.id,
                    args: type_args,
                },
                kind: HirExprKind::EnumVariant(
                    resolved.owner_name,
                    variant.name.clone(),
                    args,
                    Some(HirVariantLocation {
                        owner: enum_info.id,
                        variant_id: variant.id,
                        name: variant.name.clone(),
                    }),
                ),
                span,
            };
        }

        // Check if this is a known struct
        if let Some(hir_struct) = struct_resolution.structure {
            if let [head] = inst.name.path.as_slice() {
                self.record_source_reference(
                    Self::full_path_span(std::slice::from_ref(head)),
                    crate::source_map::SourceSymbol::Definition(hir_struct.id),
                );
            }
            let current_impl_matches = self.traversal.item_scope.struct_impl()
                == Some(type_name.as_str())
                || self.traversal.item_scope.struct_impl().is_some_and(|name| {
                    crate::lower::resolution::LowerResolutionContext::new(self)
                        .resolve_item_id(name)
                        .is_some_and(|id| id == hir_struct.id)
                });

            if !current_impl_matches && hir_struct.fields.iter().any(|field| !field.public) {
                self.diagnostics.push_with_span(
                    format!(
                        "Cannot construct struct '{}' because it has private fields",
                        crate::type_services::display::short_item_name(&type_name)
                    ),
                    span.clone(),
                );
            }

            // For generic structs, create type variables for each generic parameter
            // and infer them from field values
            let generic_params = hir_struct.generic_params.clone();

            // Create a mapping from generic param names to fresh type variables
            let fresh = self.engine.fresh_generic_args(&generic_params, &span);
            let type_var_mapping: HashMap<GenericParamId, Type> = generic_params
                .iter()
                .zip(fresh)
                .map(|(param, ty)| (param.id, ty))
                .collect();

            let mut fields = Vec::new();
            for (ident, expr) in &inst.fields {
                let mut hir_expr = self.lower_expression(expr);

                // Find the expected field type and substitute generic params
                if let Some(field_info) = hir_struct.fields.iter().find(|f| f.name == ident.name) {
                    let expected_ty = field_info.ty.substitute_generics(&type_var_mapping);
                    hir_expr = self.coerce_argument_to_expected(hir_expr, &expected_ty);
                    // Unify expected type with actual type
                    let _ = self.engine.unify(&expected_ty, &hir_expr.ty);
                }

                let field = hir_struct
                    .fields
                    .iter()
                    .find(|f| f.name == ident.name)
                    .map(|f| HirFieldLocation {
                        owner: hir_struct.id,
                        field_id: f.id,
                        name: ident.name.clone(),
                    });
                if field.is_none() {
                    self.diagnostics.push_with_span(
                        format!(
                            "struct '{}' has no field '{}'",
                            crate::type_services::display::short_item_name(&type_name),
                            ident.name
                        ),
                        ident.span.clone(),
                    );
                }
                if let Some(field) = field.as_ref() {
                    self.record_source_reference(
                        ident.span.clone(),
                        crate::source_map::SourceSymbol::Field {
                            owner: field.owner,
                            field: field.field_id,
                        },
                    );
                }
                fields.push(HirStructLiteralField {
                    name: ident.name.clone(),
                    value: hir_expr,
                    field,
                });
            }

            let missing: Vec<&str> = hir_struct
                .fields
                .iter()
                .filter(|f| !inst.fields.iter().any(|(ident, _)| ident.name == f.name))
                .map(|f| f.name.as_str())
                .collect();
            if !missing.is_empty() {
                let plural = if missing.len() == 1 { "" } else { "s" };
                self.diagnostics.push_with_span(
                    format!(
                        "missing field{plural} {} in construction of struct '{}'",
                        missing
                            .iter()
                            .map(|name| format!("'{name}'"))
                            .collect::<Vec<_>>()
                            .join(", "),
                        crate::type_services::display::short_item_name(&type_name)
                    ),
                    span.clone(),
                );
            }

            // Resolve the type variables to get actual type arguments
            let type_args: Vec<Type> = generic_params
                .iter()
                .map(|param| {
                    if let Some(tv) = type_var_mapping.get(&param.id) {
                        self.engine.resolve(tv)
                    } else {
                        Type::Error
                    }
                })
                .collect();
            HirExpr {
                ty: Type::Struct {
                    id: hir_struct.id,
                    args: type_args,
                },
                kind: HirExprKind::StructLiteral(type_name, Some(hir_struct.id), fields),
                span,
            }
        } else {
            // No later phase can give an unresolved literal a type, so report
            // it here; the Error type keeps the mistake from cascading.
            let message = self.unknown_instance_message(&segments);
            self.diagnostics.push_with_span(message, span.clone());
            let fields = inst
                .fields
                .iter()
                .map(|(ident, expr)| HirStructLiteralField {
                    name: ident.name.clone(),
                    value: self.lower_expression(expr),
                    field: None,
                })
                .collect();
            HirExpr {
                ty: Type::Error,
                kind: HirExprKind::StructLiteral(type_name, None, fields),
                span,
            }
        }
    }

    /// A bare variant name (`Some x`) is the common way to get here, so name
    /// the qualified constructor when the last segment is a known variant.
    fn unknown_instance_message(&self, segments: &[String]) -> String {
        let written = segments.join("::");
        let Some(last) = segments.last() else {
            return format!("unknown type '{written}'");
        };
        let mut owners = self
            .items
            .enumerations()
            .filter(|(_, enumeration)| {
                enumeration
                    .variants
                    .iter()
                    .any(|variant| &variant.name == last)
            })
            .map(|(_, enumeration)| format!("`{}::{last}`", enumeration.name))
            .collect::<Vec<_>>();
        owners.sort();
        owners.dedup();
        if owners.is_empty() {
            format!("unknown type '{written}'")
        } else {
            format!(
                "unknown type '{written}'; enum variants are constructed with their enum path, such as {}",
                owners.join(" or ")
            )
        }
    }

    pub(crate) fn lower_tuple(&mut self, tuple: &ast::Tuple) -> HirExpr {
        let elements: Vec<HirExpr> = tuple
            .elements
            .iter()
            .map(|e| self.lower_tuple_element(e))
            .collect();
        let span = elements
            .first()
            .map(|element| element.span.clone())
            .expect("tuple requires a source element span");
        let types: Vec<Type> = elements.iter().map(|e| e.ty.clone()).collect();
        HirExpr {
            ty: Type::Tuple(types),
            kind: HirExprKind::TupleLiteral(elements),
            span,
        }
    }
}
