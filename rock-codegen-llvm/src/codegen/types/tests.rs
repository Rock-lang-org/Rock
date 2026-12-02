use std::collections::BTreeMap;

use super::*;
use crate::types::Type;

fn intern_test_type(codegen: &mut CodeGen<'_>, ty: &Type) -> TypeId {
    codegen.type_context.intern_canonical_type(ty)
}

#[test]
fn h3_layout_errors_propagate_for_symbolic_array_lengths() {
    use crate::types::ArrayLen;
    let context = Context::create();
    let mut codegen = CodeGen::new(&context, "h3_layout");
    for len in [
        ArrayLen::Error,
        ArrayLen::Var(crate::ids::TypeVarId(7)),
        ArrayLen::Bound { depth: 0, index: 0 },
        ArrayLen::Param(crate::types::GenericParamId {
            owner: DefId::new(CrateId(0), LocalDefId(1)),
            index: 0,
        }),
    ] {
        let array = Type::Array(Box::new(Type::I64), len);
        let mut types = crate::type_context::TypeContext::new();
        let id = types.intern_canonical_type(&array);
        let tuple_id = types.intern_canonical_type(&Type::Tuple(vec![array.clone()]));
        let unit_id = types.intern_canonical_type(&Type::Unit);
        let owner = DefId::new(CrateId(0), LocalDefId(2));
        let struct_id = types.intern_canonical_type(&Type::Struct {
            id: owner,
            args: Vec::new(),
        });
        codegen.set_type_context(types);
        for result in [codegen.llvm_type_id(id), codegen.llvm_type_id(tuple_id)] {
            assert!(result.unwrap_err().message.contains("not concrete"));
        }
        assert!(codegen.callable_code_type_ids(&[id], unit_id).is_err());
        assert!(codegen.callable_code_type_ids(&[], id).is_err());
        assert!(codegen
            .llvm_param_type(&crate::mir::MirParamAbi {
                semantic_ty: id,
                pass_mode: crate::mir::MirPassMode::Direct
            })
            .is_err());
        codegen
            .nominal_layouts
            .register_struct(owner, vec![("items".to_string(), id)], Vec::new());
        assert!(codegen.llvm_type_id(struct_id).is_err());
        codegen.nominal_layouts.register_enum(
            owner,
            vec![crate::mir::MirEnumVariantLayout {
                name: "Only".to_string(),
                fields: crate::mir::MirVariantLayoutFields::Positional(vec![id]),
            }],
            Vec::new(),
        );
        assert!(codegen.enum_layout_types_by_id(owner, &[]).is_err());
    }
    for len in [0, 3] {
        let valid_array_id = intern_test_type(
            &mut codegen,
            &Type::Array(Box::new(Type::I64), ArrayLen::Value(len)),
        );
        assert_eq!(
            codegen
                .llvm_type_id(valid_array_id)
                .unwrap()
                .into_array_type()
                .len(),
            len as u32
        );
    }
    let overflow_array_id = intern_test_type(
        &mut codegen,
        &Type::Array(Box::new(Type::I64), ArrayLen::Value(u64::MAX)),
    );
    assert!(codegen.llvm_type_id(overflow_array_id).is_err());
}

use crate::ids::{AssocTypeId, CrateId, DefId, LocalDefId};
use crate::mir::{
    MirBackendContract, MirEnumVariantLayout, MirNominalLayout, MirProgram, MirProjectionKey,
    MirVariantLayoutFields,
};
use crate::types::{AssociatedTypeKey, GenericParamId};
use inkwell::context::Context;

fn load_projection_contract(
    codegen: &mut CodeGen<'_>,
    mut type_context: crate::type_context::TypeContext,
    base: &Type,
    trait_id: DefId,
    assoc_type_id: AssocTypeId,
    trait_args: &[Type],
    output: &Type,
) {
    let base = type_context.intern_type(base);
    let trait_args = trait_args
        .iter()
        .map(|arg| type_context.intern_type(arg))
        .collect();
    let output = type_context.intern_type(output);
    let mut backend_contract = MirBackendContract::default();
    backend_contract.projection_traits.insert(trait_id);
    backend_contract.projection_outputs.insert(
        MirProjectionKey {
            base,
            trait_id,
            assoc_type_id,
            trait_args,
        },
        output,
    );
    let mir = MirProgram {
        functions: BTreeMap::new(),
        type_context,
        backend_contract,
    };

    codegen.compile_program_from_mir(&mir).unwrap();
}

#[test]
fn codegen_lowers_projection_type_id_through_contract_resolution() {
    let context = inkwell::context::Context::create();
    let mut type_context = crate::type_context::TypeContext::new();
    let trait_id = DefId::new(CrateId(1), LocalDefId(1));
    let assoc_type_id = AssocTypeId(0);
    let base_ty = Type::Struct {
        id: DefId::new(CrateId(1), LocalDefId(2)),
        args: Vec::new(),
    };
    let trait_args = vec![Type::Bool];
    let projection = Type::Projection {
        ty: Box::new(base_ty.clone()),
        trait_id,
        assoc_type: AssociatedTypeKey {
            owner: trait_id,
            assoc_type_id,
        },
        trait_args: trait_args.clone(),
    };
    let projection_id = type_context.intern_type(&projection);
    let mut codegen = CodeGen::new(&context, "projection_type_id_codegen_test");
    load_projection_contract(
        &mut codegen,
        type_context,
        &base_ty,
        trait_id,
        assoc_type_id,
        &trait_args,
        &Type::U8,
    );

    assert_eq!(
        codegen
            .llvm_type_id(projection_id)
            .unwrap()
            .into_int_type()
            .get_bit_width(),
        8
    );
}

#[test]
fn enum_payload_type_uses_codegen_type_id_layout() {
    let context = inkwell::context::Context::create();
    let mut type_context = crate::type_context::TypeContext::new();
    let owner = DefId::new(CrateId(1), LocalDefId(0));
    let enum_id = DefId::new(CrateId(1), LocalDefId(1));
    let generic_ty = Type::Generic(GenericParamId { owner, index: 0 });
    let generic_id = type_context.intern_type(&generic_ty);
    let mut codegen = CodeGen::new(&context, "enum_type_id_codegen_test");
    let mut backend_contract = MirBackendContract::default();
    backend_contract.nominal_layouts.insert(
        enum_id,
        MirNominalLayout::Enum {
            id: enum_id,
            variants: vec![MirEnumVariantLayout {
                name: "Some".to_string(),
                fields: MirVariantLayoutFields::Positional(vec![generic_id]),
            }],
            generic_params: vec![GenericParamId { owner, index: 0 }],
        },
    );
    let mir = MirProgram {
        functions: BTreeMap::new(),
        type_context,
        backend_contract,
    };
    codegen.compile_program_from_mir(&mir).unwrap();

    let i64_id = intern_test_type(&mut codegen, &Type::I64);
    assert_eq!(
        codegen
            .enum_variant_payload_type_id_by_id(enum_id, &[i64_id], 0)
            .unwrap(),
        Some(i64_id),
    );
}

#[test]
fn struct_substitution_by_id_uses_contract_generic_param_ids() {
    let context = inkwell::context::Context::create();
    let mut type_context = crate::type_context::TypeContext::new();
    let mut codegen = CodeGen::new(&context, "struct_generic_id_table_test");
    let owner = DefId::new(CrateId(1), LocalDefId(7));
    let first = GenericParamId { owner, index: 0 };
    let second = GenericParamId { owner, index: 1 };
    let i64_id = type_context.intern_type(&Type::I64);
    let bool_id = type_context.intern_type(&Type::Bool);
    let mut backend_contract = MirBackendContract::default();
    backend_contract.nominal_layouts.insert(
        owner,
        MirNominalLayout::Struct {
            id: owner,
            fields: vec![("left".to_string(), i64_id), ("right".to_string(), bool_id)],
            generic_params: vec![first, second],
        },
    );
    let mir = MirProgram {
        functions: BTreeMap::new(),
        type_context,
        backend_contract,
    };
    codegen.compile_program_from_mir(&mir).unwrap();

    let subst = codegen
        .nominal_layouts
        .struct_substitution(owner, &[i64_id, bool_id]);

    assert_eq!(subst.get(&first), Some(&i64_id));
    assert_eq!(subst.get(&second), Some(&bool_id));
}

#[test]
fn test_llvm_type_for_slice_reference_is_fat() {
    let context = Context::create();
    let mut codegen = CodeGen::new(&context, "test");

    let ty_id = intern_test_type(
        &mut codegen,
        &Type::Reference {
            mutable: false,
            inner: Box::new(Type::Slice(Box::new(Type::I64))),
        },
    );
    let ty = codegen.llvm_type_id(ty_id);

    assert!(matches!(ty.unwrap(), BasicTypeEnum::StructType(_)));
}

#[test]
fn test_llvm_type_for_str_reference_is_fat() {
    let context = inkwell::context::Context::create();
    let mut codegen = CodeGen::new(&context, "test");
    let ty_id = intern_test_type(
        &mut codegen,
        &Type::Reference {
            mutable: false,
            inner: Box::new(Type::Str),
        },
    );

    assert!(codegen.llvm_type_id(ty_id).unwrap().is_struct_type());
}

#[test]
fn test_llvm_type_for_sized_reference_stays_thin() {
    let context = Context::create();
    let mut codegen = CodeGen::new(&context, "test");

    let ty_id = intern_test_type(
        &mut codegen,
        &Type::Reference {
            mutable: false,
            inner: Box::new(Type::I64),
        },
    );
    let ty = codegen.llvm_type_id(ty_id);

    assert!(matches!(ty.unwrap(), BasicTypeEnum::PointerType(_)));
}

#[test]
fn test_unknown_nominal_struct_id_fails_explicitly() {
    let context = Context::create();
    let mut codegen = CodeGen::new(&context, "test");
    codegen.set_type_context(crate::type_context::TypeContext::new());

    let struct_id = intern_test_type(
        &mut codegen,
        &Type::Struct {
            id: crate::ids::DefId::new(crate::ids::CrateId(99), crate::ids::LocalDefId(0)),
            args: Vec::new(),
        },
    );
    let error = codegen.llvm_type_id(struct_id).unwrap_err();
    assert!(error.message.contains("unknown nominal struct DefId"));
}

#[test]
fn resolve_projection_type_uses_contract_output_for_array_projection() {
    let context = Context::create();
    let mut codegen = CodeGen::new(&context, "test");
    let mut type_context = crate::type_context::TypeContext::new();
    let trait_id = DefId::new(CrateId(1), LocalDefId(1));
    let assoc_type_id = AssocTypeId(0);
    let base_ty = Type::Array(Box::new(Type::I64), crate::types::ArrayLen::Value(3));
    let trait_args = vec![Type::I64];
    let projection_id = type_context.intern_type(&Type::Projection {
        ty: Box::new(base_ty.clone()),
        trait_id,
        assoc_type: AssociatedTypeKey {
            owner: trait_id,
            assoc_type_id,
        },
        trait_args: trait_args.clone(),
    });

    load_projection_contract(
        &mut codegen,
        type_context,
        &base_ty,
        trait_id,
        assoc_type_id,
        &trait_args,
        &Type::Bool,
    );

    let resolved = codegen.normalize_projection_type_id(projection_id);
    assert!(matches!(codegen.type_view().ty(resolved), Ty::Bool));
}

#[test]
fn resolve_projection_type_requires_contract_output_for_array_projection() {
    let context = Context::create();
    let mut codegen = CodeGen::new(&context, "test");
    codegen.set_type_context(crate::type_context::TypeContext::new());
    let local_trait_id = DefId::new(CrateId(1), LocalDefId(10));
    let assoc_type_id = AssocTypeId(0);

    let projection_id = intern_test_type(
        &mut codegen,
        &Type::Projection {
            ty: Box::new(Type::Array(
                Box::new(Type::I64),
                crate::types::ArrayLen::Value(3),
            )),
            trait_id: local_trait_id,
            assoc_type: AssociatedTypeKey {
                owner: local_trait_id,
                assoc_type_id,
            },
            trait_args: vec![Type::I64],
        },
    );

    let err = codegen.llvm_type_id(projection_id).unwrap_err();
    assert!(err.message.contains("backend-forbidden type"));
}

#[test]
fn resolve_projection_type_uses_contract_output_without_projection_impls() {
    let context = Context::create();
    let mut codegen = CodeGen::new(&context, "test");
    let mut type_context = crate::type_context::TypeContext::new();
    let trait_id = DefId::new(CrateId(1), LocalDefId(10));
    let assoc_type_id = AssocTypeId(0);
    let base_ty = Type::Struct {
        id: DefId::new(CrateId(1), LocalDefId(11)),
        args: vec![Type::I64],
    };
    let trait_args = vec![Type::Bool];
    let projection_id = type_context.intern_type(&Type::Projection {
        ty: Box::new(base_ty.clone()),
        trait_id,
        assoc_type: AssociatedTypeKey {
            owner: trait_id,
            assoc_type_id,
        },
        trait_args: trait_args.clone(),
    });

    load_projection_contract(
        &mut codegen,
        type_context,
        &base_ty,
        trait_id,
        assoc_type_id,
        &trait_args,
        &Type::U8,
    );

    let resolved = codegen.normalize_projection_type_id(projection_id);
    assert!(matches!(codegen.type_view().ty(resolved), Ty::U8));
}

#[test]
fn resolve_projection_type_requires_contract_output_for_named_projection() {
    let context = Context::create();
    let mut codegen = CodeGen::new(&context, "test");
    codegen.set_type_context(crate::type_context::TypeContext::new());
    let trait_id = DefId::new(CrateId(1), LocalDefId(20));
    let assoc_type_id = AssocTypeId(0);
    let base_ty = Type::Struct {
        id: DefId::new(CrateId(1), LocalDefId(22)),
        args: vec![Type::I64],
    };

    let projection_id = intern_test_type(
        &mut codegen,
        &Type::Projection {
            ty: Box::new(base_ty),
            trait_id,
            assoc_type: AssociatedTypeKey {
                owner: trait_id,
                assoc_type_id,
            },
            trait_args: Vec::new(),
        },
    );

    let err = codegen.llvm_type_id(projection_id).unwrap_err();
    assert!(err.message.contains("backend-forbidden type"));
}

#[test]
fn resolve_projection_type_rejects_assoc_type_owned_by_different_trait() {
    let context = Context::create();
    let mut codegen = CodeGen::new(&context, "test");
    codegen.set_type_context(crate::type_context::TypeContext::new());
    let trait_id = DefId::new(CrateId(1), LocalDefId(10));
    let other_trait_id = DefId::new(CrateId(1), LocalDefId(11));
    let assoc_type_id = AssocTypeId(0);
    let base_ty = Type::Struct {
        id: DefId::new(CrateId(1), LocalDefId(13)),
        args: Vec::new(),
    };

    let projection_id = intern_test_type(
        &mut codegen,
        &Type::Projection {
            ty: Box::new(base_ty),
            trait_id,
            assoc_type: AssociatedTypeKey {
                owner: other_trait_id,
                assoc_type_id,
            },
            trait_args: vec![],
        },
    );

    assert!(matches!(
        codegen
            .type_view()
            .ty(codegen.normalize_projection_type_id(projection_id)),
        Ty::Projection { .. }
    ));
}

#[test]
fn llvm_type_id_lowers_nested_generic_structs_and_projections_without_structural_roundtrip() {
    let context = Context::create();
    let mut type_context = crate::type_context::TypeContext::new();
    let inner_id = DefId::new(CrateId(1), LocalDefId(1));
    let outer_id = DefId::new(CrateId(1), LocalDefId(2));
    let trait_id = DefId::new(CrateId(1), LocalDefId(3));
    let assoc_type_id = AssocTypeId(0);

    let inner_param = GenericParamId {
        owner: inner_id,
        index: 0,
    };
    let outer_param = GenericParamId {
        owner: outer_id,
        index: 0,
    };

    let bool_id = type_context.intern_ty(Ty::Bool);
    let u8_id = type_context.intern_ty(Ty::U8);
    let i32_id = type_context.intern_ty(Ty::I32);
    let inner_param_id = type_context.intern_ty(Ty::Generic(inner_param));
    let outer_param_id = type_context.intern_ty(Ty::Generic(outer_param));

    // Inner[U] { value: U }
    // Outer[T] { nested: Inner[(T, U8)], projected: T::Item }
    let tuple_t_u8 = type_context.intern_ty(Ty::Tuple(vec![outer_param_id, u8_id]));
    let nested_inner = type_context.intern_ty(Ty::Struct {
        id: inner_id,
        args: vec![tuple_t_u8],
    });
    let outer_proj = type_context.intern_ty(Ty::Projection {
        ty: outer_param_id,
        trait_id,
        assoc_type: AssociatedTypeKey {
            owner: trait_id,
            assoc_type_id,
        },
        trait_args: Vec::new(),
    });
    let concrete_outer = type_context.intern_ty(Ty::Struct {
        id: outer_id,
        args: vec![bool_id],
    });

    let mut backend_contract = MirBackendContract::default();
    backend_contract.nominal_layouts.insert(
        inner_id,
        MirNominalLayout::Struct {
            id: inner_id,
            fields: vec![("value".to_string(), inner_param_id)],
            generic_params: vec![inner_param],
        },
    );
    backend_contract.nominal_layouts.insert(
        outer_id,
        MirNominalLayout::Struct {
            id: outer_id,
            fields: vec![
                ("nested".to_string(), nested_inner),
                ("projected".to_string(), outer_proj),
            ],
            generic_params: vec![outer_param],
        },
    );
    backend_contract.projection_traits.insert(trait_id);
    backend_contract.projection_outputs.insert(
        MirProjectionKey {
            base: bool_id,
            trait_id,
            assoc_type_id,
            trait_args: Vec::new(),
        },
        i32_id,
    );

    let mut codegen = CodeGen::new(&context, "nested_scoped_generics");
    let mir = MirProgram {
        functions: BTreeMap::new(),
        type_context,
        backend_contract,
    };
    codegen.compile_program_from_mir(&mir).unwrap();

    let lowered = codegen.llvm_type_id(concrete_outer).unwrap();
    let struct_ty = lowered.into_struct_type();
    let fields = struct_ty.get_field_types();
    assert_eq!(fields.len(), 2);
    // Field 0: Inner[(Bool, U8)] -> struct { struct { i1, i8 } }
    let nested_struct = fields[0].into_struct_type().get_field_types()[0].into_struct_type();
    assert_eq!(
        nested_struct.get_field_types()[0]
            .into_int_type()
            .get_bit_width(),
        1
    );
    assert_eq!(
        nested_struct.get_field_types()[1]
            .into_int_type()
            .get_bit_width(),
        8
    );
    // Field 1: Bool::Item -> I32 -> i32
    assert_eq!(fields[1].into_int_type().get_bit_width(), 32);
}
