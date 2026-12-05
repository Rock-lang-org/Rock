//! Shipped function and impl bodies are encoded one by one into byte blobs
//! inside the artifact. Loaders keep the blobs and decode a body only when a
//! compilation first uses it: most programs use a small part of std, and
//! decoding every body made loading std the largest fixed cost of a compile.

use bincode::Options;
use serde::{Deserialize, Deserializer, Serialize, Serializer};

use super::hir_schema::SerializedHirImpl;
use super::product_schema::SerializedHirFunction;
use super::string_limits::{validate_body_generic_params, validate_serialized_strings};
use super::type_codec::{ProductTypeDecoder, ProductTypeEncoder};
use super::type_rows::ProductTypeTable;
use crate::artifact::artifact_format::artifact_bincode;
use crate::artifact::MAX_PRODUCT_ARTIFACT_BYTES;

/// One body, bincode-encoded on its own. Stored as raw bytes, so decoding the
/// artifact copies it without looking inside.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(in crate::artifact) struct SerializedBodyBlob(pub(in crate::artifact) Vec<u8>);

impl Serialize for SerializedBodyBlob {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_bytes(&self.0)
    }
}

impl<'de> Deserialize<'de> for SerializedBodyBlob {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct BlobVisitor;

        impl<'de> serde::de::Visitor<'de> for BlobVisitor {
            type Value = SerializedBodyBlob;

            fn expecting(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                formatter.write_str("an encoded body")
            }

            fn visit_bytes<E: serde::de::Error>(self, bytes: &[u8]) -> Result<Self::Value, E> {
                Ok(SerializedBodyBlob(bytes.to_vec()))
            }

            fn visit_byte_buf<E: serde::de::Error>(self, bytes: Vec<u8>) -> Result<Self::Value, E> {
                Ok(SerializedBodyBlob(bytes))
            }

            fn visit_seq<A: serde::de::SeqAccess<'de>>(
                self,
                mut seq: A,
            ) -> Result<Self::Value, A::Error> {
                let mut bytes = Vec::with_capacity(seq.size_hint().unwrap_or(0).min(4096));
                while let Some(byte) = seq.next_element()? {
                    bytes.push(byte);
                }
                Ok(SerializedBodyBlob(bytes))
            }
        }

        deserializer.deserialize_byte_buf(BlobVisitor)
    }
}

fn to_blob<T: Serialize>(value: &T) -> Result<SerializedBodyBlob, String> {
    validate_serialized_strings(value)?;
    artifact_bincode()
        .serialize(value)
        .map(SerializedBodyBlob)
        .map_err(|error| format!("Failed to serialize product artifact body: {error}"))
}

fn from_blob<T: for<'de> Deserialize<'de> + Serialize>(
    blob: &SerializedBodyBlob,
) -> Result<T, String> {
    let value = artifact_bincode()
        .with_limit(MAX_PRODUCT_ARTIFACT_BYTES)
        .deserialize(&blob.0)
        .map_err(|error| format!("Failed to deserialize product artifact body: {error}"))?;
    validate_serialized_strings(&value)?;
    Ok(value)
}

pub(in crate::artifact) fn encode_function_blob(
    function: &crate::hir::AcceptedHirFunction,
    encoder: &mut ProductTypeEncoder,
) -> Result<SerializedBodyBlob, String> {
    let serialized = SerializedHirFunction::encode(function, encoder)?;
    validate_body_generic_params(&serialized.name, serialized.generic_params.len())?;
    to_blob(&serialized)
}

pub(in crate::artifact) fn encode_impl_blob(
    imp: &crate::hir::AcceptedHirImpl,
    encoder: &mut ProductTypeEncoder,
) -> Result<SerializedBodyBlob, String> {
    let serialized = SerializedHirImpl::encode(imp, encoder)?;
    validate_impl_generic_params(&serialized)?;
    to_blob(&serialized)
}

pub(in crate::artifact) fn decode_function_blob(
    blob: &SerializedBodyBlob,
    decoder: &mut ProductTypeDecoder<'_>,
) -> Result<crate::hir::AcceptedHirFunction, String> {
    let serialized: SerializedHirFunction = from_blob(blob)?;
    validate_body_generic_params(&serialized.name, serialized.generic_params.len())?;
    serialized.decode(decoder)
}

pub(in crate::artifact) fn decode_impl_blob(
    blob: &SerializedBodyBlob,
    decoder: &mut ProductTypeDecoder<'_>,
) -> Result<crate::hir::AcceptedHirImpl, String> {
    let serialized: SerializedHirImpl = from_blob(blob)?;
    validate_impl_generic_params(&serialized)?;
    serialized.decode(decoder)
}

fn validate_impl_generic_params(imp: &SerializedHirImpl) -> Result<(), String> {
    validate_body_generic_params(&imp.type_name, imp.type_generics.len())?;
    validate_body_generic_params(&imp.type_name, imp.trait_generics.len())?;
    for method in imp.methods.values() {
        validate_body_generic_params(&method.name, method.generic_params.len())?;
    }
    Ok(())
}

/// The shipped bodies of a loaded artifact, kept encoded next to the type
/// table their type IDs refer to.
#[derive(Debug, Default)]
pub(crate) struct EncodedProductBodies {
    pub(in crate::artifact) type_table: ProductTypeTable,
    pub(in crate::artifact) functions:
        std::collections::BTreeMap<crate::artifact::ProductDefId, SerializedBodyBlob>,
    pub(in crate::artifact) generic_impls:
        std::collections::BTreeMap<crate::artifact::ProductDefId, SerializedBodyBlob>,
}

impl EncodedProductBodies {
    pub(crate) fn function_ids(&self) -> impl Iterator<Item = crate::artifact::ProductDefId> + '_ {
        self.functions.keys().copied()
    }

    pub(crate) fn impl_ids(&self) -> impl Iterator<Item = crate::artifact::ProductDefId> + '_ {
        self.generic_impls.keys().copied()
    }

    pub(crate) fn decode_function(
        &self,
        id: crate::artifact::ProductDefId,
    ) -> Result<crate::hir::AcceptedHirFunction, String> {
        let blob = self.functions.get(&id).ok_or_else(|| {
            format!(
                "Product artifact has no serialized body for function {}",
                id.local_id.0
            )
        })?;
        decode_function_blob(blob, &mut ProductTypeDecoder::new(&self.type_table))
    }

    pub(crate) fn decode_impl(
        &self,
        id: crate::artifact::ProductDefId,
    ) -> Result<crate::hir::AcceptedHirImpl, String> {
        let blob = self.generic_impls.get(&id).ok_or_else(|| {
            format!(
                "Product artifact has no serialized body for impl {}",
                id.local_id.0
            )
        })?;
        decode_impl_blob(blob, &mut ProductTypeDecoder::new(&self.type_table))
    }
}
