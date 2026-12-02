use super::*;

use crate::ids::{CrateId, DefId, FieldId, InstanceId, LocalDefId};

#[test]
fn mir_function_identity_is_canonical_not_display_name() {
    let id = DefId::new(CrateId(0), LocalDefId(1));
    let left = MirFunctionId::Function(id);
    let right = MirFunctionId::Function(id);

    assert_eq!(left, right);
    assert_eq!(left.display_fallback("alias"), "def#0:1");
}

#[test]
fn callable_and_field_identities_carry_existing_compiler_ids() {
    let function = DefId::new(CrateId(0), LocalDefId(2));
    let structure = DefId::new(CrateId(0), LocalDefId(3));

    assert_eq!(
        MirCallable::Resolved(MirCallableKey::Function(function)).function_id(),
        Some(MirFunctionId::Function(function))
    );
    assert_eq!(
        MirCallable::Resolved(MirCallableKey::Instance(InstanceId(7))).function_id(),
        Some(MirFunctionId::Instance(InstanceId(7)))
    );
    assert_eq!(
        MirFieldIdentity::new(structure, FieldId(1)).field_id,
        FieldId(1)
    );
}

#[test]
fn callable_intrinsic_identity_is_typed() {
    fn intrinsic_callable(id: MirIntrinsicId) -> MirCallable {
        MirCallable::Resolved(MirCallableKey::Intrinsic(id))
    }

    assert_eq!(
        intrinsic_callable(MirIntrinsicId::PtrFromParts),
        MirCallable::Resolved(MirCallableKey::Intrinsic(MirIntrinsicId::PtrFromParts))
    );
}

#[test]
fn runtime_helper_has_explicit_heap_allocation_identity() {
    assert_ne!(MirRuntimeHelper::HeapAlloc, MirRuntimeHelper::DropGlue);
}

#[test]
fn intrinsic_from_name_rejects_unknown_source_name() {
    assert!(MirIntrinsicId::from_name("NotARealIntrinsic").is_none());
}

#[test]
fn removed_make_arr_has_no_intrinsic_identity() {
    for name in ["MakeArr", "BorrowSlice", "BorrowSliceMut", "BorrowStr"] {
        assert!(MirIntrinsicId::from_name(name).is_none());
        assert!(!crate::lower::intrinsics::is_intrinsic_name(name));
    }
}
