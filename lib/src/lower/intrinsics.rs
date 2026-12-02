//! Intrinsic function type inference helpers backed by [`crate::intrinsics`].

use crate::hir::HirExpr;
use crate::intrinsics::{Intrinsic, OVERFLOW_CHECKS_INTRINSIC};
use crate::types::Type;

/// Check if a name refers to a source-callable intrinsic function.
pub fn is_intrinsic_name(name: &str) -> bool {
    name == OVERFLOW_CHECKS_INTRINSIC
        || Intrinsic::from_name(name).is_some_and(|intrinsic| intrinsic.is_source_callable())
}

/// Infer the return type of an intrinsic based on its name and arguments.
pub fn infer_intrinsic_return_type(name: &str, args: &[HirExpr]) -> Type {
    if name == OVERFLOW_CHECKS_INTRINSIC {
        return Type::Bool;
    }
    let Some(intrinsic) = Intrinsic::from_name(name) else {
        return Type::Error;
    };
    let arg_types: Vec<&Type> = args.iter().map(|arg| &arg.ty).collect();
    intrinsic.return_type(&arg_types)
}

/// Infer the expected argument types for an intrinsic call.
pub fn infer_intrinsic_arg_types(name: &str) -> Vec<Type> {
    Intrinsic::from_name(name)
        .map(|intrinsic| intrinsic.expected_arg_types())
        .unwrap_or_default()
}
