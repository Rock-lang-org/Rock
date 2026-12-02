//! Type mapping and coercion utilities for codegen.
//!
//! Handles conversion between interned Rock `TypeId` / `Ty` values and LLVM types,
//! value coercion, and projection/generic scope resolution without rebuilding
//! structural `Type` trees.

use std::collections::HashMap;

use inkwell::types::{BasicMetadataTypeEnum, BasicType, BasicTypeEnum, FunctionType, StructType};
use inkwell::values::{BasicValueEnum, IntValue, PointerValue};
use inkwell::AddressSpace;

use crate::ids::{AssocTypeId, DefId, TypeId};
use crate::mir::MirProjectionKey;
use crate::type_context::Ty;
use crate::types::{ArrayLen, GenericParamId, NominalTypeKind};

use super::{CodeGen, CodegenError};

pub(crate) struct SubstScope<'a> {
    map: &'a HashMap<GenericParamId, (TypeId, Option<&'a SubstScope<'a>>)>,
}

impl<'ctx> CodeGen<'ctx> {
    pub(crate) fn slice_layout_type(&self) -> StructType<'ctx> {
        self.context.struct_type(
            &[
                self.context.ptr_type(AddressSpace::default()).into(),
                self.context.i64_type().into(),
            ],
            false,
        )
    }

    pub(crate) fn is_fat_pointer_type_id(&self, ty: TypeId) -> bool {
        self.is_fat_pointer_type_id_scoped(ty, None)
    }

    fn is_fat_pointer_type_id_scoped(&self, ty: TypeId, scope: Option<&SubstScope<'_>>) -> bool {
        let (head, head_scope) = self.resolve_type_head(ty, scope);
        match self.type_view().ty(head) {
            Ty::Reference { inner, .. } | Ty::Pointer(inner) => {
                let (inner_head, _) = self.resolve_type_head(*inner, head_scope);
                matches!(self.type_view().ty(inner_head), Ty::Slice(_) | Ty::Str)
            }
            _ => false,
        }
    }

    pub(crate) fn normalize_projection_type_id(&self, ty: TypeId) -> TypeId {
        let (head, _) = self.resolve_type_head(ty, None);
        if self.type_id_contains_projection_scoped(head, None) {
            if let Some(resolved) = self.try_resolve_type_id_scoped(head, None) {
                return resolved;
            }
        }
        head
    }

    fn resolve_projection_key(
        &self,
        base: TypeId,
        trait_id: DefId,
        assoc_type_id: AssocTypeId,
        trait_args: Vec<TypeId>,
    ) -> Option<TypeId> {
        self.projection_outputs
            .get(&MirProjectionKey {
                base,
                trait_id,
                assoc_type_id,
                trait_args,
            })
            .copied()
    }

    fn resolve_array_len_scoped(&self, len: ArrayLen, scope: Option<&SubstScope<'_>>) -> ArrayLen {
        let ArrayLen::Param(param) = len else {
            return len;
        };
        let Some(active) = scope else {
            return len;
        };
        let Some(&(replacement, next_scope)) = active.map.get(&param) else {
            return len;
        };
        let (head, _) = self.resolve_type_head(replacement, next_scope);
        match self.type_view().ty(head) {
            Ty::ConstValue(value) => ArrayLen::Value(*value),
            Ty::Generic(next_param) => ArrayLen::Param(*next_param),
            _ => len,
        }
    }

    /// Resolves outer `Ty::Generic` bindings and top-level `Ty::Projection`
    /// outputs without mutating `TypeContext` or allocating `Type` trees.
    fn resolve_type_head<'a>(
        &self,
        mut ty: TypeId,
        mut scope: Option<&'a SubstScope<'a>>,
    ) -> (TypeId, Option<&'a SubstScope<'a>>) {
        for _ in 0..64 {
            match self.type_view().ty(ty) {
                Ty::Generic(param) => {
                    let Some(active) = scope else {
                        break;
                    };
                    let Some(&(replacement, next_scope)) = active.map.get(param) else {
                        break;
                    };
                    ty = replacement;
                    scope = next_scope;
                }
                Ty::Projection {
                    ty: base,
                    trait_id,
                    assoc_type,
                    trait_args,
                } => {
                    if assoc_type.owner != *trait_id {
                        break;
                    }
                    let Some(base_id) = self.try_resolve_type_id_scoped(*base, scope) else {
                        break;
                    };
                    let Some(arg_ids) = trait_args
                        .iter()
                        .map(|arg| self.try_resolve_type_id_scoped(*arg, scope))
                        .collect::<Option<Vec<_>>>()
                    else {
                        break;
                    };
                    let Some(output) = self.resolve_projection_key(
                        base_id,
                        *trait_id,
                        assoc_type.assoc_type_id,
                        arg_ids,
                    ) else {
                        break;
                    };
                    ty = output;
                    scope = None;
                }
                _ => break,
            }
        }
        (ty, scope)
    }

    fn type_id_contains_projection_scoped(
        &self,
        ty: TypeId,
        scope: Option<&SubstScope<'_>>,
    ) -> bool {
        let (head, head_scope) = self.resolve_type_head(ty, scope);
        match self.type_view().ty(head) {
            Ty::Projection {
                trait_id,
                assoc_type,
                ..
            } => assoc_type.owner == *trait_id,
            Ty::Slice(inner) | Ty::Pointer(inner) | Ty::Reference { inner, .. } => {
                self.type_id_contains_projection_scoped(*inner, head_scope)
            }
            Ty::Array { inner, .. } => self.type_id_contains_projection_scoped(*inner, head_scope),
            Ty::Tuple(elems) => elems
                .iter()
                .any(|elem| self.type_id_contains_projection_scoped(*elem, head_scope)),
            Ty::Struct { args, .. } | Ty::Enum { args, .. } => args
                .iter()
                .any(|arg| self.type_id_contains_projection_scoped(*arg, head_scope)),
            Ty::Apply { constructor, args } => {
                self.type_id_contains_projection_scoped(*constructor, head_scope)
                    || args
                        .iter()
                        .any(|arg| self.type_id_contains_projection_scoped(*arg, head_scope))
            }
            Ty::Function {
                params,
                ret,
                captures,
                ..
            } => {
                params
                    .iter()
                    .any(|p| self.type_id_contains_projection_scoped(*p, head_scope))
                    || self.type_id_contains_projection_scoped(*ret, head_scope)
                    || captures
                        .iter()
                        .any(|c| self.type_id_contains_projection_scoped(c.ty, head_scope))
            }
            _ => false,
        }
    }

    /// Resolves `ty` under `scope` to an existing interned `TypeId` if one exists.
    pub(crate) fn try_resolve_type_id_scoped(
        &self,
        ty: TypeId,
        scope: Option<&SubstScope<'_>>,
    ) -> Option<TypeId> {
        let (head, head_scope) = self.resolve_type_head(ty, scope);
        if head_scope.is_none() && !self.type_id_contains_projection_scoped(head, None) {
            return Some(head);
        }

        let view = self.type_view();
        match view.ty(head) {
            Ty::I8
            | Ty::I16
            | Ty::I32
            | Ty::I64
            | Ty::U8
            | Ty::U16
            | Ty::U32
            | Ty::U64
            | Ty::F32
            | Ty::F64
            | Ty::Bool
            | Ty::Str
            | Ty::Char
            | Ty::Unit
            | Ty::Never
            | Ty::ConstValue(_)
            | Ty::TypeVar(_)
            | Ty::Generic(_)
            | Ty::Constructor { .. }
            | Ty::BoundVar { .. }
            | Ty::Error => Some(head),
            Ty::Slice(inner) => {
                let next = self.try_resolve_type_id_scoped(*inner, head_scope)?;
                if next == *inner {
                    Some(head)
                } else {
                    view.find_ty(&Ty::Slice(next))
                }
            }
            Ty::Array { inner, len } => {
                let next = self.try_resolve_type_id_scoped(*inner, head_scope)?;
                let next_len = self.resolve_array_len_scoped(*len, head_scope);
                if next == *inner && next_len == *len {
                    Some(head)
                } else {
                    view.find_ty(&Ty::Array {
                        inner: next,
                        len: next_len,
                    })
                }
            }
            Ty::Tuple(elems) => {
                let next: Vec<TypeId> = elems
                    .iter()
                    .map(|elem| self.try_resolve_type_id_scoped(*elem, head_scope))
                    .collect::<Option<Vec<_>>>()?;
                if next == *elems {
                    Some(head)
                } else {
                    view.find_ty(&Ty::Tuple(next))
                }
            }
            Ty::Function {
                params,
                ret,
                safety,
                callable_kind,
                captures,
                captures_known,
            } => {
                let next_params = params
                    .iter()
                    .map(|p| self.try_resolve_type_id_scoped(*p, head_scope))
                    .collect::<Option<Vec<_>>>()?;
                let next_ret = self.try_resolve_type_id_scoped(*ret, head_scope)?;
                let mut next_captures = Vec::with_capacity(captures.len());
                for capture in captures {
                    let cap_ty = self.try_resolve_type_id_scoped(capture.ty, head_scope)?;
                    next_captures.push(crate::type_context::TyFunctionCapture {
                        kind: capture.kind,
                        effect: capture.effect,
                        ty: cap_ty,
                    });
                }
                if next_params == *params && next_ret == *ret && next_captures == *captures {
                    Some(head)
                } else {
                    view.find_ty(&Ty::Function {
                        params: next_params,
                        ret: next_ret,
                        safety: *safety,
                        callable_kind: *callable_kind,
                        captures: next_captures,
                        captures_known: *captures_known,
                    })
                }
            }
            Ty::Struct { id, args } => {
                let next_args = args
                    .iter()
                    .map(|a| self.try_resolve_type_id_scoped(*a, head_scope))
                    .collect::<Option<Vec<_>>>()?;
                if next_args == *args {
                    Some(head)
                } else {
                    view.find_ty(&Ty::Struct {
                        id: *id,
                        args: next_args,
                    })
                }
            }
            Ty::Enum { id, args } => {
                let next_args = args
                    .iter()
                    .map(|a| self.try_resolve_type_id_scoped(*a, head_scope))
                    .collect::<Option<Vec<_>>>()?;
                if next_args == *args {
                    Some(head)
                } else {
                    view.find_ty(&Ty::Enum {
                        id: *id,
                        args: next_args,
                    })
                }
            }
            Ty::Reference { mutable, inner } => {
                let next = self.try_resolve_type_id_scoped(*inner, head_scope)?;
                if next == *inner {
                    Some(head)
                } else {
                    view.find_ty(&Ty::Reference {
                        mutable: *mutable,
                        inner: next,
                    })
                }
            }
            Ty::Pointer(inner) => {
                let next = self.try_resolve_type_id_scoped(*inner, head_scope)?;
                if next == *inner {
                    Some(head)
                } else {
                    view.find_ty(&Ty::Pointer(next))
                }
            }
            Ty::Projection {
                ty: base,
                trait_id,
                assoc_type,
                trait_args,
            } => {
                let next_base = self.try_resolve_type_id_scoped(*base, head_scope)?;
                let next_args = trait_args
                    .iter()
                    .map(|a| self.try_resolve_type_id_scoped(*a, head_scope))
                    .collect::<Option<Vec<_>>>()?;
                if assoc_type.owner == *trait_id {
                    if let Some(output) = self.resolve_projection_key(
                        next_base,
                        *trait_id,
                        assoc_type.assoc_type_id,
                        next_args.clone(),
                    ) {
                        return self.try_resolve_type_id_scoped(output, None);
                    }
                }
                if next_base == *base && next_args == *trait_args {
                    Some(head)
                } else {
                    view.find_ty(&Ty::Projection {
                        ty: next_base,
                        trait_id: *trait_id,
                        assoc_type: *assoc_type,
                        trait_args: next_args,
                    })
                }
            }
            Ty::Apply { constructor, args } => {
                let next_ctor = self.try_resolve_type_id_scoped(*constructor, head_scope)?;
                let next_args = args
                    .iter()
                    .map(|a| self.try_resolve_type_id_scoped(*a, head_scope))
                    .collect::<Option<Vec<_>>>()?;
                match self.type_view().ty(next_ctor) {
                    Ty::Constructor {
                        id,
                        flavor: NominalTypeKind::Struct,
                    } => view
                        .find_ty(&Ty::Struct {
                            id: *id,
                            args: next_args.clone(),
                        })
                        .or_else(|| {
                            view.find_ty(&Ty::Apply {
                                constructor: next_ctor,
                                args: next_args,
                            })
                        }),
                    Ty::Constructor {
                        id,
                        flavor: NominalTypeKind::Enum,
                    } => view
                        .find_ty(&Ty::Enum {
                            id: *id,
                            args: next_args.clone(),
                        })
                        .or_else(|| {
                            view.find_ty(&Ty::Apply {
                                constructor: next_ctor,
                                args: next_args,
                            })
                        }),
                    _ if next_ctor == *constructor && next_args == *args => Some(head),
                    _ => view.find_ty(&Ty::Apply {
                        constructor: next_ctor,
                        args: next_args,
                    }),
                }
            }
            Ty::Lambda { params, body } => {
                let next_body = self.try_resolve_type_id_scoped(*body, head_scope)?;
                if next_body == *body {
                    Some(head)
                } else {
                    view.find_ty(&Ty::Lambda {
                        params: params.clone(),
                        body: next_body,
                    })
                }
            }
        }
    }

    /// Resolves `ty` with generic substitution `subst` and projection outputs,
    /// interning any newly instantiated `Ty` directly into `TypeContext`.
    pub(crate) fn resolve_type_id_with_subst_mut(
        &mut self,
        ty: TypeId,
        subst: &HashMap<GenericParamId, TypeId>,
    ) -> Result<TypeId, CodegenError> {
        let (head, _) = self.resolve_type_head(ty, None);
        if subst.is_empty() && !self.type_id_contains_projection_scoped(head, None) {
            return Ok(head);
        }

        let current = self.type_context.ty(head).clone();
        match current {
            Ty::I8
            | Ty::I16
            | Ty::I32
            | Ty::I64
            | Ty::U8
            | Ty::U16
            | Ty::U32
            | Ty::U64
            | Ty::F32
            | Ty::F64
            | Ty::Bool
            | Ty::Str
            | Ty::Char
            | Ty::Unit
            | Ty::Never
            | Ty::ConstValue(_)
            | Ty::TypeVar(_)
            | Ty::Constructor { .. }
            | Ty::BoundVar { .. }
            | Ty::Error => Ok(head),
            Ty::Generic(param) => {
                if let Some(&replacement) = subst.get(&param) {
                    Ok(self.normalize_projection_type_id(replacement))
                } else {
                    Ok(head)
                }
            }
            Ty::Slice(inner) => {
                let next = self.resolve_type_id_with_subst_mut(inner, subst)?;
                if next == inner {
                    Ok(head)
                } else {
                    Ok(self.type_context.intern_ty(Ty::Slice(next)))
                }
            }
            Ty::Array { inner, len } => {
                let next = self.resolve_type_id_with_subst_mut(inner, subst)?;
                let next_len = match len {
                    ArrayLen::Param(param) => match subst.get(&param) {
                        Some(&replacement) => {
                            let (resolved, _) = self.resolve_type_head(replacement, None);
                            match self.type_view().ty(resolved) {
                                Ty::ConstValue(value) => ArrayLen::Value(*value),
                                Ty::Generic(next_param) => ArrayLen::Param(*next_param),
                                _ => len,
                            }
                        }
                        None => len,
                    },
                    other => other,
                };
                if next == inner && next_len == len {
                    Ok(head)
                } else {
                    Ok(self.type_context.intern_ty(Ty::Array {
                        inner: next,
                        len: next_len,
                    }))
                }
            }
            Ty::Tuple(elems) => {
                let mut changed = false;
                let mut next = Vec::with_capacity(elems.len());
                for elem in &elems {
                    let resolved = self.resolve_type_id_with_subst_mut(*elem, subst)?;
                    changed |= resolved != *elem;
                    next.push(resolved);
                }
                if !changed {
                    Ok(head)
                } else {
                    Ok(self.type_context.intern_ty(Ty::Tuple(next)))
                }
            }
            Ty::Function {
                params,
                ret,
                safety,
                callable_kind,
                captures,
                captures_known,
            } => {
                let mut next_params = Vec::with_capacity(params.len());
                let mut changed = false;
                for param in &params {
                    let resolved = self.resolve_type_id_with_subst_mut(*param, subst)?;
                    changed |= resolved != *param;
                    next_params.push(resolved);
                }
                let next_ret = self.resolve_type_id_with_subst_mut(ret, subst)?;
                changed |= next_ret != ret;
                let mut next_captures = Vec::with_capacity(captures.len());
                for capture in &captures {
                    let cap_ty = self.resolve_type_id_with_subst_mut(capture.ty, subst)?;
                    changed |= cap_ty != capture.ty;
                    next_captures.push(crate::type_context::TyFunctionCapture {
                        kind: capture.kind,
                        effect: capture.effect,
                        ty: cap_ty,
                    });
                }
                if !changed {
                    Ok(head)
                } else {
                    Ok(self.type_context.intern_ty(Ty::Function {
                        params: next_params,
                        ret: next_ret,
                        safety,
                        callable_kind,
                        captures: next_captures,
                        captures_known,
                    }))
                }
            }
            Ty::Struct { id, args } => {
                let mut changed = false;
                let mut next_args = Vec::with_capacity(args.len());
                for arg in &args {
                    let resolved = self.resolve_type_id_with_subst_mut(*arg, subst)?;
                    changed |= resolved != *arg;
                    next_args.push(resolved);
                }
                if !changed {
                    Ok(head)
                } else {
                    Ok(self.type_context.intern_ty(Ty::Struct {
                        id,
                        args: next_args,
                    }))
                }
            }
            Ty::Enum { id, args } => {
                let mut changed = false;
                let mut next_args = Vec::with_capacity(args.len());
                for arg in &args {
                    let resolved = self.resolve_type_id_with_subst_mut(*arg, subst)?;
                    changed |= resolved != *arg;
                    next_args.push(resolved);
                }
                if !changed {
                    Ok(head)
                } else {
                    Ok(self.type_context.intern_ty(Ty::Enum {
                        id,
                        args: next_args,
                    }))
                }
            }
            Ty::Reference { mutable, inner } => {
                let next = self.resolve_type_id_with_subst_mut(inner, subst)?;
                if next == inner {
                    Ok(head)
                } else {
                    Ok(self.type_context.intern_ty(Ty::Reference {
                        mutable,
                        inner: next,
                    }))
                }
            }
            Ty::Pointer(inner) => {
                let next = self.resolve_type_id_with_subst_mut(inner, subst)?;
                if next == inner {
                    Ok(head)
                } else {
                    Ok(self.type_context.intern_ty(Ty::Pointer(next)))
                }
            }
            Ty::Projection {
                ty: base,
                trait_id,
                assoc_type,
                trait_args,
            } => {
                let next_base = self.resolve_type_id_with_subst_mut(base, subst)?;
                let mut next_args = Vec::with_capacity(trait_args.len());
                for arg in &trait_args {
                    next_args.push(self.resolve_type_id_with_subst_mut(*arg, subst)?);
                }
                if assoc_type.owner == trait_id {
                    if let Some(output) = self.resolve_projection_key(
                        next_base,
                        trait_id,
                        assoc_type.assoc_type_id,
                        next_args.clone(),
                    ) {
                        return Ok(self.normalize_projection_type_id(output));
                    }
                }
                if next_base == base && next_args == trait_args {
                    Ok(head)
                } else {
                    Ok(self.type_context.intern_ty(Ty::Projection {
                        ty: next_base,
                        trait_id,
                        assoc_type,
                        trait_args: next_args,
                    }))
                }
            }
            Ty::Apply { constructor, args } => {
                let next_ctor = self.resolve_type_id_with_subst_mut(constructor, subst)?;
                let mut next_args = Vec::with_capacity(args.len());
                for arg in &args {
                    next_args.push(self.resolve_type_id_with_subst_mut(*arg, subst)?);
                }
                match self.type_view().ty(next_ctor).clone() {
                    Ty::Constructor {
                        id,
                        flavor: NominalTypeKind::Struct,
                    } => Ok(self.type_context.intern_ty(Ty::Struct {
                        id,
                        args: next_args,
                    })),
                    Ty::Constructor {
                        id,
                        flavor: NominalTypeKind::Enum,
                    } => Ok(self.type_context.intern_ty(Ty::Enum {
                        id,
                        args: next_args,
                    })),
                    _ if next_ctor == constructor && next_args == args => Ok(head),
                    _ => Ok(self.type_context.intern_ty(Ty::Apply {
                        constructor: next_ctor,
                        args: next_args,
                    })),
                }
            }
            Ty::Lambda { params, body } => {
                let next_body = self.resolve_type_id_with_subst_mut(body, subst)?;
                if next_body == body {
                    Ok(head)
                } else {
                    Ok(self.type_context.intern_ty(Ty::Lambda {
                        params,
                        body: next_body,
                    }))
                }
            }
        }
    }

    pub(crate) fn enum_variant_payload_type_id_by_id(
        &mut self,
        enum_id: DefId,
        type_args: &[TypeId],
        variant_idx: usize,
    ) -> Result<Option<TypeId>, CodegenError> {
        let subst = self.nominal_layouts.enum_substitution(enum_id, type_args);
        let Some(fields) = self
            .nominal_layouts
            .enum_variants(&enum_id)
            .and_then(|variants| variants.get(variant_idx))
            .map(|variant| variant.fields.clone())
        else {
            return Ok(None);
        };

        let payload_id = match fields {
            crate::mir::MirVariantLayoutFields::Unit => self.type_context.intern_ty(Ty::Unit),
            crate::mir::MirVariantLayoutFields::Positional(types) => {
                if types.len() == 1 {
                    self.resolve_type_id_with_subst_mut(types[0], &subst)?
                } else {
                    let elem_ids = types
                        .iter()
                        .map(|ty| self.resolve_type_id_with_subst_mut(*ty, &subst))
                        .collect::<Result<Vec<_>, _>>()?;
                    self.type_context.intern_ty(Ty::Tuple(elem_ids))
                }
            }
            crate::mir::MirVariantLayoutFields::Named(fields) => {
                let elem_ids = fields
                    .iter()
                    .map(|(_, ty)| self.resolve_type_id_with_subst_mut(*ty, &subst))
                    .collect::<Result<Vec<_>, _>>()?;
                self.type_context.intern_ty(Ty::Tuple(elem_ids))
            }
        };

        Ok(Some(self.normalize_projection_type_id(payload_id)))
    }

    fn struct_field_projection_type_id(
        &mut self,
        id: DefId,
        args: &[TypeId],
        index: usize,
    ) -> Result<TypeId, CodegenError> {
        let fields = self
            .nominal_layouts
            .struct_fields(&id)
            .ok_or_else(|| CodegenError::layout(format!("Unknown MIR struct DefId {:?}", id)))?;
        let (_, field_ty) = fields.get(index).ok_or_else(|| {
            CodegenError::layout(format!(
                "MIR struct field index {} is out of bounds for {:?}",
                index, id
            ))
        })?;
        let field_ty = *field_ty;
        let subst = self.nominal_layouts.struct_substitution(id, args);
        self.resolve_type_id_with_subst_mut(field_ty, &subst)
    }

    pub(crate) fn mir_field_projection_type_id(
        &mut self,
        ty: TypeId,
        index: usize,
    ) -> Result<TypeId, CodegenError> {
        let resolved = self.normalize_projection_type_id(ty);
        match self.type_view().ty(resolved).clone() {
            Ty::Tuple(fields) => fields.get(index).copied().ok_or_else(|| {
                CodegenError::layout(format!("MIR tuple field index {} is out of bounds", index))
            }),
            Ty::Struct { id, args } => self.struct_field_projection_type_id(id, &args, index),
            Ty::Apply { constructor, args } => {
                let (ctor_head, _) = self.resolve_type_head(constructor, None);
                if let Ty::Constructor {
                    id,
                    flavor: NominalTypeKind::Struct,
                } = *self.type_view().ty(ctor_head)
                {
                    return self.struct_field_projection_type_id(id, &args, index);
                }
                Err(CodegenError::layout(format!(
                    "MIR field projection expected aggregate, got {} in {}",
                    self.display_type_id_for_diagnostic(resolved),
                    self.current_function
                        .map(|function| function.get_name().to_string_lossy().into_owned())
                        .unwrap_or_else(|| "<unknown>".to_string())
                )))
            }
            _ => Err(CodegenError::layout(format!(
                "MIR field projection expected aggregate, got {} in {}",
                self.display_type_id_for_diagnostic(resolved),
                self.current_function
                    .map(|function| function.get_name().to_string_lossy().into_owned())
                    .unwrap_or_else(|| "<unknown>".to_string())
            ))),
        }
    }

    pub(crate) fn enum_variant_payload_is_unwrapped(
        &self,
        enum_id: DefId,
        variant_index: usize,
    ) -> Result<bool, CodegenError> {
        let variant = self
            .nominal_layouts
            .enum_variants(&enum_id)
            .and_then(|variants| variants.get(variant_index))
            .ok_or_else(|| CodegenError::layout("Missing enum variant payload layout"))?;
        Ok(matches!(
            &variant.fields,
            crate::mir::MirVariantLayoutFields::Positional(fields) if fields.len() == 1
        ))
    }

    pub(crate) fn enum_layout_types_by_id(
        &self,
        id: DefId,
        type_args: &[TypeId],
    ) -> Result<Vec<BasicTypeEnum<'ctx>>, CodegenError> {
        self.enum_layout_types_scoped(id, type_args, None)
    }

    fn enum_layout_types_scoped(
        &self,
        id: DefId,
        type_args: &[TypeId],
        outer_scope: Option<&SubstScope<'_>>,
    ) -> Result<Vec<BasicTypeEnum<'ctx>>, CodegenError> {
        let variants = self
            .nominal_layouts
            .enum_variants(&id)
            .ok_or_else(|| CodegenError::layout(format!("unknown nominal enum DefId {id:?}")))?;
        let raw_subst = self.nominal_layouts.enum_substitution(id, type_args);
        let scoped_map: HashMap<GenericParamId, (TypeId, Option<&SubstScope<'_>>)> = raw_subst
            .into_iter()
            .map(|(param, arg)| (param, (arg, outer_scope)))
            .collect();
        let enum_scope = SubstScope { map: &scoped_map };

        let mut field_types = vec![self.context.i32_type().into()];
        for variant in variants {
            let payload_llvm = match &variant.fields {
                crate::mir::MirVariantLayoutFields::Unit => self.context.i64_type().into(),
                crate::mir::MirVariantLayoutFields::Positional(types) if types.len() == 1 => {
                    self.llvm_type_id_scoped(types[0], Some(&enum_scope))?
                }
                crate::mir::MirVariantLayoutFields::Positional(types) => {
                    let elem_types = types
                        .iter()
                        .map(|ty| self.llvm_type_id_scoped(*ty, Some(&enum_scope)))
                        .collect::<Result<Vec<_>, _>>()?;
                    self.context.struct_type(&elem_types, false).into()
                }
                crate::mir::MirVariantLayoutFields::Named(fields) => {
                    let elem_types = fields
                        .iter()
                        .map(|(_, ty)| self.llvm_type_id_scoped(*ty, Some(&enum_scope)))
                        .collect::<Result<Vec<_>, _>>()?;
                    self.context.struct_type(&elem_types, false).into()
                }
            };
            field_types.push(payload_llvm);
        }
        Ok(field_types)
    }

    pub(crate) fn callable_type(&self) -> StructType<'ctx> {
        let ptr_ty = self.context.ptr_type(AddressSpace::default());
        self.context
            .struct_type(&[ptr_ty.into(), ptr_ty.into()], false)
    }

    pub(crate) fn callable_code_type_ids(
        &self,
        param_types: &[TypeId],
        ret_type: TypeId,
    ) -> Result<FunctionType<'ctx>, CodegenError> {
        let ptr_ty = self.context.ptr_type(AddressSpace::default());
        let mut params: Vec<BasicMetadataTypeEnum<'ctx>> = vec![ptr_ty.into()];
        params.extend(
            param_types
                .iter()
                .map(|t| self.llvm_type_id(*t).map(BasicMetadataTypeEnum::from))
                .collect::<Result<Vec<_>, _>>()?,
        );

        let (ret_head, _) = self.resolve_type_head(ret_type, None);
        Ok(if self.type_view().is_unit(ret_head) {
            self.context.void_type().fn_type(&params, false)
        } else {
            self.llvm_type_id(ret_head)?.fn_type(&params, false)
        })
    }

    pub(crate) fn llvm_type_id(&self, ty: TypeId) -> Result<BasicTypeEnum<'ctx>, CodegenError> {
        if self.type_view().kind(ty) != &crate::type_services::kind::Kind::Type {
            return Err(CodegenError::internal(
                "backend layout requested for non-runtime TypeId",
            ));
        }
        self.llvm_type_id_scoped(ty, None)
    }

    fn llvm_type_id_scoped(
        &self,
        ty: TypeId,
        scope: Option<&SubstScope<'_>>,
    ) -> Result<BasicTypeEnum<'ctx>, CodegenError> {
        let (head, head_scope) = self.resolve_type_head(ty, scope);

        Ok(match self.type_view().ty(head) {
            Ty::I8 | Ty::U8 => self.context.i8_type().into(),
            Ty::I16 | Ty::U16 => self.context.i16_type().into(),
            Ty::I32 | Ty::U32 => self.context.i32_type().into(),
            Ty::I64 | Ty::U64 => self.context.i64_type().into(),
            Ty::F32 => self.context.f32_type().into(),
            Ty::F64 => self.context.f64_type().into(),
            Ty::Bool => self.context.bool_type().into(),
            Ty::Char => self.context.i32_type().into(),
            Ty::Unit | Ty::Never => self.context.i64_type().into(),
            Ty::Str | Ty::Slice(_) => self.slice_layout_type().into(),
            Ty::Array { inner, len } => {
                let resolved_len = self.resolve_array_len_scoped(*len, head_scope);
                let len = resolved_len
                    .concrete()
                    .ok_or_else(|| CodegenError::non_concrete_array_len(resolved_len))?;
                let len = u32::try_from(len).map_err(|_| {
                    CodegenError::layout("array length exceeds the LLVM array layout limit")
                })?;
                self.llvm_type_id_scoped(*inner, head_scope)?
                    .array_type(len)
                    .into()
            }
            Ty::Tuple(elems) => {
                let field_types: Vec<BasicTypeEnum<'ctx>> = elems
                    .iter()
                    .map(|t| self.llvm_type_id_scoped(*t, head_scope))
                    .collect::<Result<_, _>>()?;
                self.context.struct_type(&field_types, false).into()
            }
            Ty::Struct { id, args } => self.struct_llvm_type_id_scoped(id, args, head_scope)?,
            Ty::Enum { id, args } => self.enum_llvm_type_id_scoped(*id, args, head_scope)?,
            Ty::Apply { constructor, args } => {
                let (ctor_head, _) = self.resolve_type_head(*constructor, head_scope);
                match self.type_view().ty(ctor_head) {
                    Ty::Constructor {
                        id,
                        flavor: NominalTypeKind::Struct,
                    } => self.struct_llvm_type_id_scoped(id, args, head_scope)?,
                    Ty::Constructor {
                        id,
                        flavor: NominalTypeKind::Enum,
                    } => self.enum_llvm_type_id_scoped(*id, args, head_scope)?,
                    _ => {
                        return Err(CodegenError::internal(format!(
                            "backend-forbidden type reached LLVM lowering: {}",
                            self.display_type_id_for_diagnostic(head)
                        )));
                    }
                }
            }
            Ty::Function { .. } => self.callable_type().into(),
            Ty::Reference { .. } | Ty::Pointer(_)
                if self.is_fat_pointer_type_id_scoped(head, head_scope) =>
            {
                self.slice_layout_type().into()
            }
            Ty::Reference { .. } | Ty::Pointer(_) => {
                self.context.ptr_type(AddressSpace::default()).into()
            }
            Ty::TypeVar(_)
            | Ty::Generic(_)
            | Ty::Projection { .. }
            | Ty::Constructor { .. }
            | Ty::Lambda { .. }
            | Ty::BoundVar { .. }
            | Ty::ConstValue(_)
            | Ty::Error => {
                return Err(CodegenError::internal(format!(
                    "backend-forbidden type reached LLVM lowering: {}",
                    self.display_type_id_for_diagnostic(head)
                )));
            }
        })
    }

    fn struct_llvm_type_id_scoped(
        &self,
        id: &DefId,
        args: &[TypeId],
        head_scope: Option<&SubstScope<'_>>,
    ) -> Result<BasicTypeEnum<'ctx>, CodegenError> {
        let fields = self
            .nominal_layouts
            .struct_fields(id)
            .ok_or_else(|| CodegenError::layout(format!("unknown nominal struct DefId {id:?}")))?;
        let raw_subst = self.nominal_layouts.struct_substitution(*id, args);
        let scoped_map: HashMap<GenericParamId, (TypeId, Option<&SubstScope<'_>>)> = raw_subst
            .into_iter()
            .map(|(param, arg)| (param, (arg, head_scope)))
            .collect();
        let struct_scope = SubstScope { map: &scoped_map };
        let field_types: Vec<BasicTypeEnum<'ctx>> = fields
            .iter()
            .map(|(_, field_ty)| self.llvm_type_id_scoped(*field_ty, Some(&struct_scope)))
            .collect::<Result<_, _>>()?;
        Ok(self.context.struct_type(&field_types, false).into())
    }

    fn enum_llvm_type_id_scoped(
        &self,
        id: DefId,
        args: &[TypeId],
        head_scope: Option<&SubstScope<'_>>,
    ) -> Result<BasicTypeEnum<'ctx>, CodegenError> {
        let layout_types = self.enum_layout_types_scoped(id, args, head_scope)?;
        Ok(self.context.struct_type(&layout_types, false).into())
    }

    pub(crate) fn build_callable_value(
        &self,
        code_ptr: PointerValue<'ctx>,
        env_ptr: PointerValue<'ctx>,
    ) -> Result<BasicValueEnum<'ctx>, CodegenError> {
        let callable_ty = self.callable_type();
        let mut callable = callable_ty.get_undef();
        callable = self
            .builder
            .build_insert_value(callable, code_ptr, 0, "callable_code")
            .map_err(|e| CodegenError::from(format!("Failed to store callable code ptr: {}", e)))?
            .into_struct_value();
        callable = self
            .builder
            .build_insert_value(callable, env_ptr, 1, "callable_env")
            .map_err(|e| CodegenError::from(format!("Failed to store callable env ptr: {}", e)))?
            .into_struct_value();

        Ok(callable.into())
    }

    /// Coerce a value to a target LLVM type (int truncation/extension)
    pub(crate) fn coerce_value(
        &self,
        val: BasicValueEnum<'ctx>,
        target_ty: BasicTypeEnum<'ctx>,
    ) -> Result<BasicValueEnum<'ctx>, CodegenError> {
        match (val, target_ty) {
            (BasicValueEnum::IntValue(iv), BasicTypeEnum::IntType(target_int)) => {
                let src_width = iv.get_type().get_bit_width();
                let tgt_width = target_int.get_bit_width();
                if src_width == tgt_width {
                    Ok(val)
                } else if src_width > tgt_width {
                    Ok(self
                        .builder
                        .build_int_truncate(iv, target_int, "trunc")
                        .map_err(|e| CodegenError::from(format!("Failed to truncate: {}", e)))?
                        .into())
                } else {
                    Ok(self
                        .builder
                        .build_int_s_extend(iv, target_int, "sext")
                        .map_err(|e| CodegenError::from(format!("Failed to extend: {}", e)))?
                        .into())
                }
            }
            (BasicValueEnum::FloatValue(fv), BasicTypeEnum::FloatType(target_float)) => {
                if fv.get_type() == target_float {
                    Ok(val)
                } else {
                    Ok(val)
                }
            }
            _ => Ok(val),
        }
    }

    /// Ensure two integer values have the same bit width by extending the narrower one
    pub(crate) fn coerce_int_widths(
        &self,
        l: IntValue<'ctx>,
        r: IntValue<'ctx>,
    ) -> Result<(IntValue<'ctx>, IntValue<'ctx>), CodegenError> {
        let l_width = l.get_type().get_bit_width();
        let r_width = r.get_type().get_bit_width();

        if l_width == r_width {
            return Ok((l, r));
        }

        if l_width > r_width {
            let r_ext = self
                .builder
                .build_int_s_extend(r, l.get_type(), "sext")
                .map_err(|e| CodegenError::from(format!("Failed to extend int: {}", e)))?;
            Ok((l, r_ext))
        } else {
            let l_ext = self
                .builder
                .build_int_s_extend(l, r.get_type(), "sext")
                .map_err(|e| CodegenError::from(format!("Failed to extend int: {}", e)))?;
            Ok((l_ext, r))
        }
    }

    /// Ensure two unsigned integer values have the same bit width by zero-extending the narrower one.
    pub(crate) fn coerce_uint_widths(
        &self,
        l: IntValue<'ctx>,
        r: IntValue<'ctx>,
    ) -> Result<(IntValue<'ctx>, IntValue<'ctx>), CodegenError> {
        let l_width = l.get_type().get_bit_width();
        let r_width = r.get_type().get_bit_width();

        if l_width == r_width {
            return Ok((l, r));
        }

        if l_width > r_width {
            let r_ext = self
                .builder
                .build_int_z_extend(r, l.get_type(), "zext")
                .map_err(|e| CodegenError::from(format!("Failed to extend unsigned int: {}", e)))?;
            Ok((l, r_ext))
        } else {
            let l_ext = self
                .builder
                .build_int_z_extend(l, r.get_type(), "zext")
                .map_err(|e| CodegenError::from(format!("Failed to extend unsigned int: {}", e)))?;
            Ok((l_ext, r))
        }
    }
}

#[cfg(test)]
mod tests;
