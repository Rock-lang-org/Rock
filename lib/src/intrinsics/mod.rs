//! Canonical compiler intrinsic definitions shared by lowering, inference,
//! MIR, and code generation.
//!
//! This is a leaf module depending only on [`crate::types`], breaking any
//! reverse-layer dependency from lowering or inference into MIR.

pub mod integer;

use std::fmt;

use crate::types::Type;

pub use integer::{IntegerIntrinsic, IntegerMode, IntegerOp};

/// Intrinsic name evaluated during monomorphization to the active overflow-check
/// policy boolean (`~OverflowChecks!`).
pub const OVERFLOW_CHECKS_INTRINSIC: &str = "OverflowChecks";

/// How an intrinsic determines its expected argument and return types.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum IntrinsicSigKind {
    /// Binary op `(T, T) -> T` (or first arg type during lowering).
    BinarySame(PrimTy),
    /// Unary op `(T) -> T` (or first arg type during lowering).
    UnarySame(PrimTy),
    /// Binary comparison `(T, T) -> Bool`.
    BinaryCmp(PrimTy),
    /// Bool binary op `(Bool, Bool) -> Bool`.
    BoolBinary,
    /// Bool unary op `(Bool) -> Bool`.
    BoolUnary,
    /// Custom/polymorphic signature handled per variant.
    Special,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum PrimTy {
    I8,
    I16,
    I32,
    I64,
    U8,
    U16,
    U32,
    U64,
    F32,
    F64,
    Bool,
}

impl PrimTy {
    fn to_type(self) -> Type {
        match self {
            Self::I8 => Type::I8,
            Self::I16 => Type::I16,
            Self::I32 => Type::I32,
            Self::I64 => Type::I64,
            Self::U8 => Type::U8,
            Self::U16 => Type::U16,
            Self::U32 => Type::U32,
            Self::U64 => Type::U64,
            Self::F32 => Type::F32,
            Self::F64 => Type::F64,
            Self::Bool => Type::Bool,
        }
    }
}

macro_rules! define_intrinsics {
    (
        $(
            $(#[$meta:meta])*
            $variant:ident => {
                name: $name:literal,
                source: $source:expr,
                value: $value:expr,
                type_only: $type_only:expr,
                sig: $sig:expr $(,)?
            }
        ),* $(,)?
    ) => {
        #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
        pub enum Intrinsic {
            Integer(IntegerIntrinsic),
            $(
                $(#[$meta])*
                $variant,
            )*
        }

        impl Intrinsic {
            pub fn from_name(name: &str) -> Option<Self> {
                if let Some(integer) = IntegerIntrinsic::from_name(name) {
                    return Some(Self::Integer(integer));
                }
                Some(match name {
                    $($name => Self::$variant,)*
                    _ => return None,
                })
            }

            pub fn as_str(&self) -> &'static str {
                match self {
                    Self::Integer(integer) => integer.as_str(),
                    $(Self::$variant => $name,)*
                }
            }

            /// Whether Rock source code may invoke this intrinsic via `~Name`.
            pub fn is_source_callable(&self) -> bool {
                match self {
                    Self::Integer(_) => true,
                    $(Self::$variant => $source,)*
                }
            }

            pub fn is_value_intrinsic(&self) -> bool {
                match self {
                    Self::Integer(_) => false,
                    $(Self::$variant => $value,)*
                }
            }

            pub fn is_type_only(&self) -> bool {
                match self {
                    Self::Integer(_) => false,
                    $(Self::$variant => $type_only,)*
                }
            }

            fn sig_kind(&self) -> IntrinsicSigKind {
                match self {
                    Self::Integer(_) => IntrinsicSigKind::Special,
                    $(Self::$variant => $sig,)*
                }
            }
        }
    };
}

define_intrinsics! {
    // Arithmetic: all numeric types
    I8Add  => { name: "I8Add",  source: true, value: true, type_only: false, sig: IntrinsicSigKind::BinarySame(PrimTy::I8) },
    I16Add => { name: "I16Add", source: true, value: true, type_only: false, sig: IntrinsicSigKind::BinarySame(PrimTy::I16) },
    I32Add => { name: "I32Add", source: true, value: true, type_only: false, sig: IntrinsicSigKind::BinarySame(PrimTy::I32) },
    I64Add => { name: "I64Add", source: true, value: true, type_only: false, sig: IntrinsicSigKind::BinarySame(PrimTy::I64) },
    U8Add  => { name: "U8Add",  source: true, value: true, type_only: false, sig: IntrinsicSigKind::BinarySame(PrimTy::U8) },
    U16Add => { name: "U16Add", source: true, value: true, type_only: false, sig: IntrinsicSigKind::BinarySame(PrimTy::U16) },
    U32Add => { name: "U32Add", source: true, value: true, type_only: false, sig: IntrinsicSigKind::BinarySame(PrimTy::U32) },
    U64Add => { name: "U64Add", source: true, value: true, type_only: false, sig: IntrinsicSigKind::BinarySame(PrimTy::U64) },
    F32Add => { name: "F32Add", source: true, value: true, type_only: false, sig: IntrinsicSigKind::BinarySame(PrimTy::F32) },
    F64Add => { name: "F64Add", source: true, value: true, type_only: false, sig: IntrinsicSigKind::BinarySame(PrimTy::F64) },

    I8Sub  => { name: "I8Sub",  source: true, value: true, type_only: false, sig: IntrinsicSigKind::BinarySame(PrimTy::I8) },
    I16Sub => { name: "I16Sub", source: true, value: true, type_only: false, sig: IntrinsicSigKind::BinarySame(PrimTy::I16) },
    I32Sub => { name: "I32Sub", source: true, value: true, type_only: false, sig: IntrinsicSigKind::BinarySame(PrimTy::I32) },
    I64Sub => { name: "I64Sub", source: true, value: true, type_only: false, sig: IntrinsicSigKind::BinarySame(PrimTy::I64) },
    U8Sub  => { name: "U8Sub",  source: true, value: true, type_only: false, sig: IntrinsicSigKind::BinarySame(PrimTy::U8) },
    U16Sub => { name: "U16Sub", source: true, value: true, type_only: false, sig: IntrinsicSigKind::BinarySame(PrimTy::U16) },
    U32Sub => { name: "U32Sub", source: true, value: true, type_only: false, sig: IntrinsicSigKind::BinarySame(PrimTy::U32) },
    U64Sub => { name: "U64Sub", source: true, value: true, type_only: false, sig: IntrinsicSigKind::BinarySame(PrimTy::U64) },
    F32Sub => { name: "F32Sub", source: true, value: true, type_only: false, sig: IntrinsicSigKind::BinarySame(PrimTy::F32) },
    F64Sub => { name: "F64Sub", source: true, value: true, type_only: false, sig: IntrinsicSigKind::BinarySame(PrimTy::F64) },

    I8Mul  => { name: "I8Mul",  source: true, value: true, type_only: false, sig: IntrinsicSigKind::BinarySame(PrimTy::I8) },
    I16Mul => { name: "I16Mul", source: true, value: true, type_only: false, sig: IntrinsicSigKind::BinarySame(PrimTy::I16) },
    I32Mul => { name: "I32Mul", source: true, value: true, type_only: false, sig: IntrinsicSigKind::BinarySame(PrimTy::I32) },
    I64Mul => { name: "I64Mul", source: true, value: true, type_only: false, sig: IntrinsicSigKind::BinarySame(PrimTy::I64) },
    U8Mul  => { name: "U8Mul",  source: true, value: true, type_only: false, sig: IntrinsicSigKind::BinarySame(PrimTy::U8) },
    U16Mul => { name: "U16Mul", source: true, value: true, type_only: false, sig: IntrinsicSigKind::BinarySame(PrimTy::U16) },
    U32Mul => { name: "U32Mul", source: true, value: true, type_only: false, sig: IntrinsicSigKind::BinarySame(PrimTy::U32) },
    U64Mul => { name: "U64Mul", source: true, value: true, type_only: false, sig: IntrinsicSigKind::BinarySame(PrimTy::U64) },
    F32Mul => { name: "F32Mul", source: true, value: true, type_only: false, sig: IntrinsicSigKind::BinarySame(PrimTy::F32) },
    F64Mul => { name: "F64Mul", source: true, value: true, type_only: false, sig: IntrinsicSigKind::BinarySame(PrimTy::F64) },

    I8Div  => { name: "I8Div",  source: true, value: true, type_only: false, sig: IntrinsicSigKind::BinarySame(PrimTy::I8) },
    I16Div => { name: "I16Div", source: true, value: true, type_only: false, sig: IntrinsicSigKind::BinarySame(PrimTy::I16) },
    I32Div => { name: "I32Div", source: true, value: true, type_only: false, sig: IntrinsicSigKind::BinarySame(PrimTy::I32) },
    I64Div => { name: "I64Div", source: true, value: true, type_only: false, sig: IntrinsicSigKind::BinarySame(PrimTy::I64) },
    U8Div  => { name: "U8Div",  source: true, value: true, type_only: false, sig: IntrinsicSigKind::BinarySame(PrimTy::U8) },
    U16Div => { name: "U16Div", source: true, value: true, type_only: false, sig: IntrinsicSigKind::BinarySame(PrimTy::U16) },
    U32Div => { name: "U32Div", source: true, value: true, type_only: false, sig: IntrinsicSigKind::BinarySame(PrimTy::U32) },
    U64Div => { name: "U64Div", source: true, value: true, type_only: false, sig: IntrinsicSigKind::BinarySame(PrimTy::U64) },
    F32Div => { name: "F32Div", source: true, value: true, type_only: false, sig: IntrinsicSigKind::BinarySame(PrimTy::F32) },
    F64Div => { name: "F64Div", source: true, value: true, type_only: false, sig: IntrinsicSigKind::BinarySame(PrimTy::F64) },

    I8Mod  => { name: "I8Mod",  source: true, value: true, type_only: false, sig: IntrinsicSigKind::BinarySame(PrimTy::I8) },
    I16Mod => { name: "I16Mod", source: true, value: true, type_only: false, sig: IntrinsicSigKind::BinarySame(PrimTy::I16) },
    I32Mod => { name: "I32Mod", source: true, value: true, type_only: false, sig: IntrinsicSigKind::BinarySame(PrimTy::I32) },
    I64Mod => { name: "I64Mod", source: true, value: true, type_only: false, sig: IntrinsicSigKind::BinarySame(PrimTy::I64) },
    U8Mod  => { name: "U8Mod",  source: true, value: true, type_only: false, sig: IntrinsicSigKind::BinarySame(PrimTy::U8) },
    U16Mod => { name: "U16Mod", source: true, value: true, type_only: false, sig: IntrinsicSigKind::BinarySame(PrimTy::U16) },
    U32Mod => { name: "U32Mod", source: true, value: true, type_only: false, sig: IntrinsicSigKind::BinarySame(PrimTy::U32) },
    U64Mod => { name: "U64Mod", source: true, value: true, type_only: false, sig: IntrinsicSigKind::BinarySame(PrimTy::U64) },
    F32Mod => { name: "F32Mod", source: true, value: true, type_only: false, sig: IntrinsicSigKind::BinarySame(PrimTy::F32) },
    F64Mod => { name: "F64Mod", source: true, value: true, type_only: false, sig: IntrinsicSigKind::BinarySame(PrimTy::F64) },

    // Negation: signed integers and floats
    I8Neg  => { name: "I8Neg",  source: true, value: true, type_only: false, sig: IntrinsicSigKind::UnarySame(PrimTy::I8) },
    I16Neg => { name: "I16Neg", source: true, value: true, type_only: false, sig: IntrinsicSigKind::UnarySame(PrimTy::I16) },
    I32Neg => { name: "I32Neg", source: true, value: true, type_only: false, sig: IntrinsicSigKind::UnarySame(PrimTy::I32) },
    I64Neg => { name: "I64Neg", source: true, value: true, type_only: false, sig: IntrinsicSigKind::UnarySame(PrimTy::I64) },
    F32Neg => { name: "F32Neg", source: true, value: true, type_only: false, sig: IntrinsicSigKind::UnarySame(PrimTy::F32) },
    F64Neg => { name: "F64Neg", source: true, value: true, type_only: false, sig: IntrinsicSigKind::UnarySame(PrimTy::F64) },

    // Comparisons
    I8Lt  => { name: "I8Lt",  source: true, value: true, type_only: false, sig: IntrinsicSigKind::BinaryCmp(PrimTy::I8) },
    I16Lt => { name: "I16Lt", source: true, value: true, type_only: false, sig: IntrinsicSigKind::BinaryCmp(PrimTy::I16) },
    I32Lt => { name: "I32Lt", source: true, value: true, type_only: false, sig: IntrinsicSigKind::BinaryCmp(PrimTy::I32) },
    I64Lt => { name: "I64Lt", source: true, value: true, type_only: false, sig: IntrinsicSigKind::BinaryCmp(PrimTy::I64) },
    U8Lt  => { name: "U8Lt",  source: true, value: true, type_only: false, sig: IntrinsicSigKind::BinaryCmp(PrimTy::U8) },
    U16Lt => { name: "U16Lt", source: true, value: true, type_only: false, sig: IntrinsicSigKind::BinaryCmp(PrimTy::U16) },
    U32Lt => { name: "U32Lt", source: true, value: true, type_only: false, sig: IntrinsicSigKind::BinaryCmp(PrimTy::U32) },
    U64Lt => { name: "U64Lt", source: true, value: true, type_only: false, sig: IntrinsicSigKind::BinaryCmp(PrimTy::U64) },
    F32Lt => { name: "F32Lt", source: true, value: true, type_only: false, sig: IntrinsicSigKind::BinaryCmp(PrimTy::F32) },
    F64Lt => { name: "F64Lt", source: true, value: true, type_only: false, sig: IntrinsicSigKind::BinaryCmp(PrimTy::F64) },

    I8Le  => { name: "I8Le",  source: true, value: true, type_only: false, sig: IntrinsicSigKind::BinaryCmp(PrimTy::I8) },
    I16Le => { name: "I16Le", source: true, value: true, type_only: false, sig: IntrinsicSigKind::BinaryCmp(PrimTy::I16) },
    I32Le => { name: "I32Le", source: true, value: true, type_only: false, sig: IntrinsicSigKind::BinaryCmp(PrimTy::I32) },
    I64Le => { name: "I64Le", source: true, value: true, type_only: false, sig: IntrinsicSigKind::BinaryCmp(PrimTy::I64) },
    U8Le  => { name: "U8Le",  source: true, value: true, type_only: false, sig: IntrinsicSigKind::BinaryCmp(PrimTy::U8) },
    U16Le => { name: "U16Le", source: true, value: true, type_only: false, sig: IntrinsicSigKind::BinaryCmp(PrimTy::U16) },
    U32Le => { name: "U32Le", source: true, value: true, type_only: false, sig: IntrinsicSigKind::BinaryCmp(PrimTy::U32) },
    U64Le => { name: "U64Le", source: true, value: true, type_only: false, sig: IntrinsicSigKind::BinaryCmp(PrimTy::U64) },
    F32Le => { name: "F32Le", source: true, value: true, type_only: false, sig: IntrinsicSigKind::BinaryCmp(PrimTy::F32) },
    F64Le => { name: "F64Le", source: true, value: true, type_only: false, sig: IntrinsicSigKind::BinaryCmp(PrimTy::F64) },

    I8Gt  => { name: "I8Gt",  source: true, value: true, type_only: false, sig: IntrinsicSigKind::BinaryCmp(PrimTy::I8) },
    I16Gt => { name: "I16Gt", source: true, value: true, type_only: false, sig: IntrinsicSigKind::BinaryCmp(PrimTy::I16) },
    I32Gt => { name: "I32Gt", source: true, value: true, type_only: false, sig: IntrinsicSigKind::BinaryCmp(PrimTy::I32) },
    I64Gt => { name: "I64Gt", source: true, value: true, type_only: false, sig: IntrinsicSigKind::BinaryCmp(PrimTy::I64) },
    U8Gt  => { name: "U8Gt",  source: true, value: true, type_only: false, sig: IntrinsicSigKind::BinaryCmp(PrimTy::U8) },
    U16Gt => { name: "U16Gt", source: true, value: true, type_only: false, sig: IntrinsicSigKind::BinaryCmp(PrimTy::U16) },
    U32Gt => { name: "U32Gt", source: true, value: true, type_only: false, sig: IntrinsicSigKind::BinaryCmp(PrimTy::U32) },
    U64Gt => { name: "U64Gt", source: true, value: true, type_only: false, sig: IntrinsicSigKind::BinaryCmp(PrimTy::U64) },
    F32Gt => { name: "F32Gt", source: true, value: true, type_only: false, sig: IntrinsicSigKind::BinaryCmp(PrimTy::F32) },
    F64Gt => { name: "F64Gt", source: true, value: true, type_only: false, sig: IntrinsicSigKind::BinaryCmp(PrimTy::F64) },

    I8Ge  => { name: "I8Ge",  source: true, value: true, type_only: false, sig: IntrinsicSigKind::BinaryCmp(PrimTy::I8) },
    I16Ge => { name: "I16Ge", source: true, value: true, type_only: false, sig: IntrinsicSigKind::BinaryCmp(PrimTy::I16) },
    I32Ge => { name: "I32Ge", source: true, value: true, type_only: false, sig: IntrinsicSigKind::BinaryCmp(PrimTy::I32) },
    I64Ge => { name: "I64Ge", source: true, value: true, type_only: false, sig: IntrinsicSigKind::BinaryCmp(PrimTy::I64) },
    U8Ge  => { name: "U8Ge",  source: true, value: true, type_only: false, sig: IntrinsicSigKind::BinaryCmp(PrimTy::U8) },
    U16Ge => { name: "U16Ge", source: true, value: true, type_only: false, sig: IntrinsicSigKind::BinaryCmp(PrimTy::U16) },
    U32Ge => { name: "U32Ge", source: true, value: true, type_only: false, sig: IntrinsicSigKind::BinaryCmp(PrimTy::U32) },
    U64Ge => { name: "U64Ge", source: true, value: true, type_only: false, sig: IntrinsicSigKind::BinaryCmp(PrimTy::U64) },
    F32Ge => { name: "F32Ge", source: true, value: true, type_only: false, sig: IntrinsicSigKind::BinaryCmp(PrimTy::F32) },
    F64Ge => { name: "F64Ge", source: true, value: true, type_only: false, sig: IntrinsicSigKind::BinaryCmp(PrimTy::F64) },

    I8Eq   => { name: "I8Eq",   source: true, value: true, type_only: false, sig: IntrinsicSigKind::BinaryCmp(PrimTy::I8) },
    I16Eq  => { name: "I16Eq",  source: true, value: true, type_only: false, sig: IntrinsicSigKind::BinaryCmp(PrimTy::I16) },
    I32Eq  => { name: "I32Eq",  source: true, value: true, type_only: false, sig: IntrinsicSigKind::BinaryCmp(PrimTy::I32) },
    I64Eq  => { name: "I64Eq",  source: true, value: true, type_only: false, sig: IntrinsicSigKind::BinaryCmp(PrimTy::I64) },
    U8Eq   => { name: "U8Eq",   source: true, value: true, type_only: false, sig: IntrinsicSigKind::BinaryCmp(PrimTy::U8) },
    U16Eq  => { name: "U16Eq",  source: true, value: true, type_only: false, sig: IntrinsicSigKind::BinaryCmp(PrimTy::U16) },
    U32Eq  => { name: "U32Eq",  source: true, value: true, type_only: false, sig: IntrinsicSigKind::BinaryCmp(PrimTy::U32) },
    U64Eq  => { name: "U64Eq",  source: true, value: true, type_only: false, sig: IntrinsicSigKind::BinaryCmp(PrimTy::U64) },
    F32Eq  => { name: "F32Eq",  source: true, value: true, type_only: false, sig: IntrinsicSigKind::BinaryCmp(PrimTy::F32) },
    F64Eq  => { name: "F64Eq",  source: true, value: true, type_only: false, sig: IntrinsicSigKind::BinaryCmp(PrimTy::F64) },
    BoolEq => { name: "BoolEq", source: true, value: true, type_only: false, sig: IntrinsicSigKind::BinaryCmp(PrimTy::Bool) },

    I8Ne   => { name: "I8Ne",   source: true, value: true, type_only: false, sig: IntrinsicSigKind::BinaryCmp(PrimTy::I8) },
    I16Ne  => { name: "I16Ne",  source: true, value: true, type_only: false, sig: IntrinsicSigKind::BinaryCmp(PrimTy::I16) },
    I32Ne  => { name: "I32Ne",  source: true, value: true, type_only: false, sig: IntrinsicSigKind::BinaryCmp(PrimTy::I32) },
    I64Ne  => { name: "I64Ne",  source: true, value: true, type_only: false, sig: IntrinsicSigKind::BinaryCmp(PrimTy::I64) },
    U8Ne   => { name: "U8Ne",   source: true, value: true, type_only: false, sig: IntrinsicSigKind::BinaryCmp(PrimTy::U8) },
    U16Ne  => { name: "U16Ne",  source: true, value: true, type_only: false, sig: IntrinsicSigKind::BinaryCmp(PrimTy::U16) },
    U32Ne  => { name: "U32Ne",  source: true, value: true, type_only: false, sig: IntrinsicSigKind::BinaryCmp(PrimTy::U32) },
    U64Ne  => { name: "U64Ne",  source: true, value: true, type_only: false, sig: IntrinsicSigKind::BinaryCmp(PrimTy::U64) },
    F32Ne  => { name: "F32Ne",  source: true, value: true, type_only: false, sig: IntrinsicSigKind::BinaryCmp(PrimTy::F32) },
    F64Ne  => { name: "F64Ne",  source: true, value: true, type_only: false, sig: IntrinsicSigKind::BinaryCmp(PrimTy::F64) },
    BoolNe => { name: "BoolNe", source: true, value: true, type_only: false, sig: IntrinsicSigKind::BinaryCmp(PrimTy::Bool) },

    // Bitwise: integers only
    I8And  => { name: "I8And",  source: true, value: true, type_only: false, sig: IntrinsicSigKind::BinarySame(PrimTy::I8) },
    I16And => { name: "I16And", source: true, value: true, type_only: false, sig: IntrinsicSigKind::BinarySame(PrimTy::I16) },
    I32And => { name: "I32And", source: true, value: true, type_only: false, sig: IntrinsicSigKind::BinarySame(PrimTy::I32) },
    I64And => { name: "I64And", source: true, value: true, type_only: false, sig: IntrinsicSigKind::BinarySame(PrimTy::I64) },
    U8And  => { name: "U8And",  source: true, value: true, type_only: false, sig: IntrinsicSigKind::BinarySame(PrimTy::U8) },
    U16And => { name: "U16And", source: true, value: true, type_only: false, sig: IntrinsicSigKind::BinarySame(PrimTy::U16) },
    U32And => { name: "U32And", source: true, value: true, type_only: false, sig: IntrinsicSigKind::BinarySame(PrimTy::U32) },
    U64And => { name: "U64And", source: true, value: true, type_only: false, sig: IntrinsicSigKind::BinarySame(PrimTy::U64) },

    I8Or   => { name: "I8Or",   source: true, value: true, type_only: false, sig: IntrinsicSigKind::BinarySame(PrimTy::I8) },
    I16Or  => { name: "I16Or",  source: true, value: true, type_only: false, sig: IntrinsicSigKind::BinarySame(PrimTy::I16) },
    I32Or  => { name: "I32Or",  source: true, value: true, type_only: false, sig: IntrinsicSigKind::BinarySame(PrimTy::I32) },
    I64Or  => { name: "I64Or",  source: true, value: true, type_only: false, sig: IntrinsicSigKind::BinarySame(PrimTy::I64) },
    U8Or   => { name: "U8Or",   source: true, value: true, type_only: false, sig: IntrinsicSigKind::BinarySame(PrimTy::U8) },
    U16Or  => { name: "U16Or",  source: true, value: true, type_only: false, sig: IntrinsicSigKind::BinarySame(PrimTy::U16) },
    U32Or  => { name: "U32Or",  source: true, value: true, type_only: false, sig: IntrinsicSigKind::BinarySame(PrimTy::U32) },
    U64Or  => { name: "U64Or",  source: true, value: true, type_only: false, sig: IntrinsicSigKind::BinarySame(PrimTy::U64) },

    I8Xor  => { name: "I8Xor",  source: true, value: true, type_only: false, sig: IntrinsicSigKind::BinarySame(PrimTy::I8) },
    I16Xor => { name: "I16Xor", source: true, value: true, type_only: false, sig: IntrinsicSigKind::BinarySame(PrimTy::I16) },
    I32Xor => { name: "I32Xor", source: true, value: true, type_only: false, sig: IntrinsicSigKind::BinarySame(PrimTy::I32) },
    I64Xor => { name: "I64Xor", source: true, value: true, type_only: false, sig: IntrinsicSigKind::BinarySame(PrimTy::I64) },
    U8Xor  => { name: "U8Xor",  source: true, value: true, type_only: false, sig: IntrinsicSigKind::BinarySame(PrimTy::U8) },
    U16Xor => { name: "U16Xor", source: true, value: true, type_only: false, sig: IntrinsicSigKind::BinarySame(PrimTy::U16) },
    U32Xor => { name: "U32Xor", source: true, value: true, type_only: false, sig: IntrinsicSigKind::BinarySame(PrimTy::U32) },
    U64Xor => { name: "U64Xor", source: true, value: true, type_only: false, sig: IntrinsicSigKind::BinarySame(PrimTy::U64) },

    I8Not  => { name: "I8Not",  source: true, value: true, type_only: false, sig: IntrinsicSigKind::UnarySame(PrimTy::I8) },
    I16Not => { name: "I16Not", source: true, value: true, type_only: false, sig: IntrinsicSigKind::UnarySame(PrimTy::I16) },
    I32Not => { name: "I32Not", source: true, value: true, type_only: false, sig: IntrinsicSigKind::UnarySame(PrimTy::I32) },
    I64Not => { name: "I64Not", source: true, value: true, type_only: false, sig: IntrinsicSigKind::UnarySame(PrimTy::I64) },
    U8Not  => { name: "U8Not",  source: true, value: true, type_only: false, sig: IntrinsicSigKind::UnarySame(PrimTy::U8) },
    U16Not => { name: "U16Not", source: true, value: true, type_only: false, sig: IntrinsicSigKind::UnarySame(PrimTy::U16) },
    U32Not => { name: "U32Not", source: true, value: true, type_only: false, sig: IntrinsicSigKind::UnarySame(PrimTy::U32) },
    U64Not => { name: "U64Not", source: true, value: true, type_only: false, sig: IntrinsicSigKind::UnarySame(PrimTy::U64) },

    I8Shl  => { name: "I8Shl",  source: true, value: true, type_only: false, sig: IntrinsicSigKind::BinarySame(PrimTy::I8) },
    I16Shl => { name: "I16Shl", source: true, value: true, type_only: false, sig: IntrinsicSigKind::BinarySame(PrimTy::I16) },
    I32Shl => { name: "I32Shl", source: true, value: true, type_only: false, sig: IntrinsicSigKind::BinarySame(PrimTy::I32) },
    I64Shl => { name: "I64Shl", source: true, value: true, type_only: false, sig: IntrinsicSigKind::BinarySame(PrimTy::I64) },
    U8Shl  => { name: "U8Shl",  source: true, value: true, type_only: false, sig: IntrinsicSigKind::BinarySame(PrimTy::U8) },
    U16Shl => { name: "U16Shl", source: true, value: true, type_only: false, sig: IntrinsicSigKind::BinarySame(PrimTy::U16) },
    U32Shl => { name: "U32Shl", source: true, value: true, type_only: false, sig: IntrinsicSigKind::BinarySame(PrimTy::U32) },
    U64Shl => { name: "U64Shl", source: true, value: true, type_only: false, sig: IntrinsicSigKind::BinarySame(PrimTy::U64) },

    I8Shr  => { name: "I8Shr",  source: true, value: true, type_only: false, sig: IntrinsicSigKind::BinarySame(PrimTy::I8) },
    I16Shr => { name: "I16Shr", source: true, value: true, type_only: false, sig: IntrinsicSigKind::BinarySame(PrimTy::I16) },
    I32Shr => { name: "I32Shr", source: true, value: true, type_only: false, sig: IntrinsicSigKind::BinarySame(PrimTy::I32) },
    I64Shr => { name: "I64Shr", source: true, value: true, type_only: false, sig: IntrinsicSigKind::BinarySame(PrimTy::I64) },
    U8Shr  => { name: "U8Shr",  source: true, value: true, type_only: false, sig: IntrinsicSigKind::BinarySame(PrimTy::U8) },
    U16Shr => { name: "U16Shr", source: true, value: true, type_only: false, sig: IntrinsicSigKind::BinarySame(PrimTy::U16) },
    U32Shr => { name: "U32Shr", source: true, value: true, type_only: false, sig: IntrinsicSigKind::BinarySame(PrimTy::U32) },
    U64Shr => { name: "U64Shr", source: true, value: true, type_only: false, sig: IntrinsicSigKind::BinarySame(PrimTy::U64) },

    // Bool logical ops
    BoolAnd => { name: "BoolAnd", source: true, value: true, type_only: false, sig: IntrinsicSigKind::BoolBinary },
    BoolOr  => { name: "BoolOr",  source: true, value: true, type_only: false, sig: IntrinsicSigKind::BoolBinary },
    BoolXor => { name: "BoolXor", source: true, value: true, type_only: false, sig: IntrinsicSigKind::BoolBinary },
    BoolNot => { name: "BoolNot", source: true, value: true, type_only: false, sig: IntrinsicSigKind::BoolUnary },

    // Compiler-internal MIR intrinsics (not callable by source name)
    ArrayRefToSlice => { name: "ArrayRefToSlice", source: false, value: false, type_only: false, sig: IntrinsicSigKind::Special },
    /// Compiler-generated whole-array decomposition into owned tuple fields.
    ArrayUnpack     => { name: "ArrayUnpack",     source: false, value: false, type_only: false, sig: IntrinsicSigKind::Special },

    // Array / memory / pointer / atomic intrinsics
    ArrayLen          => { name: "ArrayLen",          source: true, value: false, type_only: true,  sig: IntrinsicSigKind::Special },
    PtrOffset         => { name: "PtrOffset",         source: true, value: false, type_only: false, sig: IntrinsicSigKind::Special },
    PtrFromParts      => { name: "PtrFromParts",      source: true, value: true,  type_only: false, sig: IntrinsicSigKind::Special },
    ArrPtr            => { name: "ArrPtr",            source: true, value: false, type_only: false, sig: IntrinsicSigKind::Special },
    SizeOf            => { name: "SizeOf",            source: true, value: false, type_only: true,  sig: IntrinsicSigKind::Special },
    DropInPlace       => { name: "DropInPlace",       source: true, value: false, type_only: false, sig: IntrinsicSigKind::Special },
    Forget            => { name: "Forget",            source: true, value: false, type_only: false, sig: IntrinsicSigKind::Special },
    AtomicU64Exchange => { name: "AtomicU64Exchange", source: true, value: true,  type_only: false, sig: IntrinsicSigKind::Special },
    AtomicU64FetchAdd => { name: "AtomicU64FetchAdd", source: true, value: true,  type_only: false, sig: IntrinsicSigKind::Special },
    AtomicU64FetchSub => { name: "AtomicU64FetchSub", source: true, value: true,  type_only: false, sig: IntrinsicSigKind::Special },
    AtomicU64Store    => { name: "AtomicU64Store",    source: true, value: false, type_only: false, sig: IntrinsicSigKind::Special },
}

impl Intrinsic {
    /// Expected argument types for fixed-signature intrinsics.
    /// Generic/polymorphic intrinsics return an empty `Vec` and are checked at the call site.
    pub fn expected_arg_types(&self) -> Vec<Type> {
        match self.sig_kind() {
            IntrinsicSigKind::BinarySame(prim) | IntrinsicSigKind::BinaryCmp(prim) => {
                let ty = prim.to_type();
                vec![ty.clone(), ty]
            }
            IntrinsicSigKind::UnarySame(prim) => vec![prim.to_type()],
            IntrinsicSigKind::BoolBinary => vec![Type::Bool, Type::Bool],
            IntrinsicSigKind::BoolUnary => vec![Type::Bool],
            IntrinsicSigKind::Special => match self {
                Self::AtomicU64Exchange
                | Self::AtomicU64FetchAdd
                | Self::AtomicU64FetchSub
                | Self::AtomicU64Store => vec![Type::Pointer(Box::new(Type::U64)), Type::U64],
                _ => Vec::new(),
            },
        }
    }

    /// Infer the return type of this intrinsic given its lowered argument types.
    pub fn return_type(&self, arg_types: &[&Type]) -> Type {
        match self {
            Self::Integer(integer) => {
                let operand = arg_types.first().copied().cloned().unwrap_or(Type::Error);
                if integer.mode == IntegerMode::Overflowing {
                    Type::Tuple(vec![operand, Type::Bool])
                } else {
                    operand
                }
            }
            Self::ArrayLen | Self::SizeOf => Type::I64,
            Self::DropInPlace | Self::Forget | Self::AtomicU64Store => Type::Unit,
            Self::AtomicU64Exchange | Self::AtomicU64FetchAdd | Self::AtomicU64FetchSub => {
                Type::U64
            }
            Self::PtrOffset => arg_types
                .first()
                .copied()
                .cloned()
                .unwrap_or_else(|| Type::Pointer(Box::new(Type::U8))),
            Self::ArrPtr => {
                if let Some(first) = arg_types.first() {
                    match first {
                        Type::Slice(elem_ty) => return Type::Pointer(elem_ty.clone()),
                        Type::Reference { inner, .. } => match inner.as_ref() {
                            Type::Slice(elem_ty) | Type::Array(elem_ty, _) => {
                                return Type::Pointer(elem_ty.clone());
                            }
                            Type::Str => return Type::Pointer(Box::new(Type::U8)),
                            _ => {}
                        },
                        _ => {}
                    }
                }
                Type::Pointer(Box::new(Type::U8))
            }
            Self::PtrFromParts | Self::ArrayRefToSlice | Self::ArrayUnpack => {
                arg_types.first().copied().cloned().unwrap_or(Type::Error)
            }
            _ => match self.sig_kind() {
                IntrinsicSigKind::BinaryCmp(_)
                | IntrinsicSigKind::BoolBinary
                | IntrinsicSigKind::BoolUnary => Type::Bool,
                IntrinsicSigKind::BinarySame(prim) | IntrinsicSigKind::UnarySame(prim) => arg_types
                    .first()
                    .copied()
                    .cloned()
                    .unwrap_or_else(|| prim.to_type()),
                IntrinsicSigKind::Special => Type::Error,
            },
        }
    }
}

impl fmt::Display for Intrinsic {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn source_callable_excludes_internal_mir_intrinsics() {
        assert!(!Intrinsic::ArrayRefToSlice.is_source_callable());
        assert!(!Intrinsic::ArrayUnpack.is_source_callable());
        assert!(Intrinsic::I64Add.is_source_callable());
        assert!(Intrinsic::ArrayLen.is_source_callable());
        assert!(Intrinsic::Integer(IntegerIntrinsic {
            op: IntegerOp::Add,
            mode: IntegerMode::Checked,
        })
        .is_source_callable());
    }

    #[test]
    fn intrinsic_round_trips_and_infers_signatures() {
        assert_eq!(Intrinsic::from_name("I64Add"), Some(Intrinsic::I64Add));
        assert_eq!(Intrinsic::I64Add.as_str(), "I64Add");
        assert_eq!(
            Intrinsic::I64Add.expected_arg_types(),
            vec![Type::I64, Type::I64]
        );
        assert_eq!(Intrinsic::I64Lt.return_type(&[]), Type::Bool);
        assert_eq!(Intrinsic::BoolAnd.return_type(&[]), Type::Bool);
        assert_eq!(
            Intrinsic::AtomicU64Store.expected_arg_types(),
            vec![Type::Pointer(Box::new(Type::U64)), Type::U64]
        );
        assert_eq!(Intrinsic::AtomicU64Store.return_type(&[]), Type::Unit);
    }
}
