mod body_blobs;
mod collection_codec;
mod const_conversion;
mod expr_conversion;
mod generic_conversion;
mod hir_body_conversion;
mod hir_item_conversion;
mod hir_schema;
mod interface_conversion;
mod product_schema;
mod products_conversion;
mod string_limits;
mod type_codec;
mod type_graph_validation;
mod type_rows;

use crate::artifact::CompilerProducts;
use product_schema::SerializedCompilerProducts;
use type_codec::{ProductTypeDecoder, ProductTypeEncoder};

pub(crate) use body_blobs::EncodedProductBodies;
pub(super) use product_schema::SerializedProductArtifact;
pub(super) use string_limits::validate_portable_artifact_limits_with_initial_string_bytes;

pub(super) fn products_to_artifact(
    products: &CompilerProducts,
    format_version: u32,
) -> Result<SerializedProductArtifact, String> {
    let mut encoder = ProductTypeEncoder::new();
    let products = SerializedCompilerProducts::encode(products, &mut encoder)?;
    let type_table = encoder.finish();

    Ok(SerializedProductArtifact {
        format_version,
        type_table,
        products,
    })
}

/// Decodes a `SerializedProductArtifact` whose string/table/declaration limits
/// were already validated upon deserialization.
pub(super) fn artifact_to_products(
    artifact: SerializedProductArtifact,
) -> Result<CompilerProducts, String> {
    let mut decoder = ProductTypeDecoder::new(&artifact.type_table);
    artifact.products.decode(&mut decoder)
}

/// Decodes everything but the function and impl bodies, which stay encoded
/// next to the type table until a compilation uses them.
pub(super) fn artifact_to_products_keeping_bodies_encoded(
    artifact: SerializedProductArtifact,
) -> Result<(CompilerProducts, EncodedProductBodies), String> {
    let SerializedProductArtifact {
        type_table,
        products,
        ..
    } = artifact;
    let mut decoder = ProductTypeDecoder::new(&type_table);
    let (products, (functions, generic_impls)) = products.decode_keeping_blobs(&mut decoder)?;
    drop(decoder);
    Ok((
        products,
        EncodedProductBodies {
            type_table,
            functions,
            generic_impls,
        },
    ))
}

#[cfg(test)]
pub(crate) mod tests;
