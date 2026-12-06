//! Exported `const` values: each const's evaluated value ships in the
//! library interface, so dependents never need the initializer.

use serde::{Deserialize, Serialize};

use super::type_codec::{ProductTypeDecoder, ProductTypeEncoder};
use super::type_rows::ProductTypeId;
use crate::hir::{ConstField, ConstValue, HirConst};
use crate::ids::{DefId, FieldId};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub(in crate::artifact) struct SerializedHirConst {
    pub ty: ProductTypeId,
    pub value: SerializedConstValue,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub(in crate::artifact) enum SerializedConstValue {
    Int(i128),
    Float(f64),
    Bool(bool),
    Char(char),
    Str(String),
    Unit,
    Tuple(Vec<SerializedConstValue>),
    Array(Vec<SerializedConstValue>),
    Struct {
        id: DefId,
        name: String,
        fields: Vec<SerializedConstField>,
    },
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub(in crate::artifact) struct SerializedConstField {
    pub name: String,
    pub field_id: FieldId,
    pub ty: ProductTypeId,
    pub value: SerializedConstValue,
}

impl SerializedHirConst {
    pub(super) fn encode(
        value: &HirConst,
        encoder: &mut ProductTypeEncoder,
    ) -> Result<Self, String> {
        Ok(Self {
            ty: encoder.encode_type(&value.ty)?,
            value: SerializedConstValue::encode(&value.value, encoder)?,
        })
    }

    pub(super) fn decode(self, decoder: &mut ProductTypeDecoder<'_>) -> Result<HirConst, String> {
        Ok(HirConst {
            ty: decoder.decode_type(self.ty)?,
            value: self.value.decode(decoder)?,
        })
    }
}

impl SerializedConstValue {
    fn encode(value: &ConstValue, encoder: &mut ProductTypeEncoder) -> Result<Self, String> {
        Ok(match value {
            ConstValue::Int(value) => Self::Int(*value),
            ConstValue::Float(value) => Self::Float(*value),
            ConstValue::Bool(value) => Self::Bool(*value),
            ConstValue::Char(value) => Self::Char(*value),
            ConstValue::Str(value) => Self::Str(value.clone()),
            ConstValue::Unit => Self::Unit,
            ConstValue::Tuple(values) => Self::Tuple(
                values
                    .iter()
                    .map(|value| Self::encode(value, encoder))
                    .collect::<Result<_, _>>()?,
            ),
            ConstValue::Array(values) => Self::Array(
                values
                    .iter()
                    .map(|value| Self::encode(value, encoder))
                    .collect::<Result<_, _>>()?,
            ),
            ConstValue::Struct { id, name, fields } => Self::Struct {
                id: *id,
                name: name.clone(),
                fields: fields
                    .iter()
                    .map(|field| {
                        Ok(SerializedConstField {
                            name: field.name.clone(),
                            field_id: field.field_id,
                            ty: encoder.encode_type(&field.ty)?,
                            value: Self::encode(&field.value, encoder)?,
                        })
                    })
                    .collect::<Result<_, String>>()?,
            },
        })
    }

    fn decode(self, decoder: &mut ProductTypeDecoder<'_>) -> Result<ConstValue, String> {
        Ok(match self {
            Self::Int(value) => ConstValue::Int(value),
            Self::Float(value) => ConstValue::Float(value),
            Self::Bool(value) => ConstValue::Bool(value),
            Self::Char(value) => ConstValue::Char(value),
            Self::Str(value) => ConstValue::Str(value),
            Self::Unit => ConstValue::Unit,
            Self::Tuple(values) => ConstValue::Tuple(
                values
                    .into_iter()
                    .map(|value| value.decode(decoder))
                    .collect::<Result<_, _>>()?,
            ),
            Self::Array(values) => ConstValue::Array(
                values
                    .into_iter()
                    .map(|value| value.decode(decoder))
                    .collect::<Result<_, _>>()?,
            ),
            Self::Struct { id, name, fields } => ConstValue::Struct {
                id,
                name,
                fields: fields
                    .into_iter()
                    .map(|field| {
                        Ok(ConstField {
                            name: field.name,
                            field_id: field.field_id,
                            ty: decoder.decode_type(field.ty)?,
                            value: field.value.decode(decoder)?,
                        })
                    })
                    .collect::<Result<_, String>>()?,
            },
        })
    }
}
