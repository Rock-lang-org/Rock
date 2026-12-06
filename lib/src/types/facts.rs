use super::visit::{type_any, visit_type};
use super::{CaptureKind, Type};

impl Type {
    pub fn is_integer(&self) -> bool {
        matches!(
            self,
            Type::I8
                | Type::I16
                | Type::I32
                | Type::I64
                | Type::U8
                | Type::U16
                | Type::U32
                | Type::U64
        )
    }

    pub(crate) fn fits_integer_literal(&self, value: i128) -> bool {
        match self {
            Type::I8 => i8::try_from(value).is_ok(),
            Type::I16 => i16::try_from(value).is_ok(),
            Type::I32 => i32::try_from(value).is_ok(),
            Type::I64 => i64::try_from(value).is_ok(),
            Type::U8 => u8::try_from(value).is_ok(),
            Type::U16 => u16::try_from(value).is_ok(),
            Type::U32 => u32::try_from(value).is_ok(),
            Type::U64 => u64::try_from(value).is_ok(),
            _ => false,
        }
    }

    pub fn is_signed_integer(&self) -> bool {
        matches!(self, Type::I8 | Type::I16 | Type::I32 | Type::I64)
    }

    pub fn is_unsigned_integer(&self) -> bool {
        matches!(self, Type::U8 | Type::U16 | Type::U32 | Type::U64)
    }

    pub fn is_float(&self) -> bool {
        matches!(self, Type::F32 | Type::F64)
    }

    pub fn is_numeric(&self) -> bool {
        self.is_integer() || self.is_float()
    }

    pub fn is_type_var(&self) -> bool {
        matches!(self, Type::TypeVar(_))
    }

    pub fn is_concrete(&self) -> bool {
        let mut concrete = true;
        visit_type(self, &mut |nested: &Type| {
            concrete &= !matches!(
                nested,
                Type::TypeVar(_)
                    | Type::Generic(_)
                    | Type::Projection { .. }
                    | Type::Constructor { .. }
                    | Type::Apply { .. }
                    | Type::Lambda { .. }
                    | Type::BoundVar { .. }
            );
        });
        concrete
    }

    fn is_closed_constructor_value(&self) -> bool {
        match self {
            Type::Constructor { .. } => true,
            Type::Apply { constructor, args } => {
                constructor.is_closed_constructor_value()
                    && args.iter().all(Type::is_concrete_type_argument)
            }
            Type::Lambda { body, .. } => !type_any(body, |nested| {
                matches!(
                    nested,
                    Type::TypeVar(_) | Type::Generic(_) | Type::Projection { .. } | Type::Error
                )
            }),
            _ => false,
        }
    }

    /// Specialization arguments may be closed constructors rather than runtime values.
    pub fn is_concrete_type_argument(&self) -> bool {
        matches!(self, Type::ConstValue(_))
            || self.is_codegen_concrete()
            || self.is_closed_constructor_value()
    }

    pub fn is_codegen_concrete(&self) -> bool {
        fn runtime_type(ty: &Type) -> bool {
            match ty {
                Type::Array(inner, len) => len.is_concrete() && runtime_type(inner),
                Type::Slice(inner) | Type::Pointer(inner) => runtime_type(inner),
                Type::Reference { inner, .. } => runtime_type(inner),
                Type::Tuple(elements) => elements.iter().all(runtime_type),
                Type::Function {
                    params,
                    ret,
                    captures,
                    ..
                } => {
                    params.iter().all(runtime_type)
                        && runtime_type(ret)
                        && captures.iter().all(|capture| runtime_type(&capture.ty))
                }
                Type::Struct { args, .. } | Type::Enum { args, .. } => {
                    args.iter().all(Type::is_concrete_type_argument)
                }
                Type::TypeVar(_)
                | Type::Generic(_)
                | Type::Projection { .. }
                | Type::Constructor { .. }
                | Type::Apply { .. }
                | Type::Lambda { .. }
                | Type::BoundVar { .. }
                | Type::ConstValue(_)
                | Type::ConstItem(_)
                | Type::Error => false,
                Type::I8
                | Type::I16
                | Type::I32
                | Type::I64
                | Type::U8
                | Type::U16
                | Type::U32
                | Type::U64
                | Type::F32
                | Type::F64
                | Type::Bool
                | Type::Str
                | Type::Char
                | Type::Unit
                | Type::Never => true,
            }
        }

        runtime_type(self)
    }

    /// Check if this type implements Copy (can be implicitly copied).
    pub fn is_copy(&self) -> bool {
        match self {
            Type::I8 | Type::I16 | Type::I32 | Type::I64 => true,
            Type::U8 | Type::U16 | Type::U32 | Type::U64 => true,
            Type::F32 | Type::F64 => true,
            Type::Bool | Type::Char | Type::Unit => true,
            Type::Reference { mutable: false, .. } => true,
            Type::Reference { mutable: true, .. } => false,
            Type::Pointer(_) => true,
            // Arrow types may hold a type-erased environment. Only callable
            // item constants can be duplicated without transferring ownership.
            Type::Function { .. } => false,
            Type::Tuple(elems) => elems.iter().all(Type::is_copy),
            Type::Array(elem, _) => elem.is_copy(),
            Type::Str => true,
            Type::Slice(_) => true,
            Type::Projection { .. } => false,
            Type::Struct { .. } => false,
            Type::Enum { .. } => false,
            Type::TypeVar(_)
            | Type::Generic(_)
            | Type::Constructor { .. }
            | Type::Apply { .. }
            | Type::Lambda { .. }
            | Type::BoundVar { .. }
            | Type::Error
            | Type::ConstValue(_)
            | Type::ConstItem(_)
            | Type::Never => false,
        }
    }

    pub fn contains_reference(&self) -> bool {
        match self {
            Type::Reference { .. } => true,
            Type::Array(inner, _) | Type::Slice(inner) => inner.contains_reference(),
            Type::Tuple(elems)
            | Type::Struct { args: elems, .. }
            | Type::Enum { args: elems, .. } => elems.iter().any(Type::contains_reference),
            Type::Function {
                params,
                ret,
                captures,
                ..
            } => {
                params.iter().any(Type::contains_reference)
                    || ret.contains_reference()
                    || captures.iter().any(|capture| match capture.kind {
                        CaptureKind::SharedBorrow | CaptureKind::MutableBorrow => true,
                        CaptureKind::Move => capture.ty.contains_reference(),
                    })
            }
            Type::Projection { ty, trait_args, .. } => {
                ty.contains_reference() || trait_args.iter().any(Type::contains_reference)
            }
            Type::Apply { constructor, args } => {
                constructor.contains_reference() || args.iter().any(Type::contains_reference)
            }
            Type::Lambda { body, .. } => body.contains_reference(),
            _ => false,
        }
    }
}
