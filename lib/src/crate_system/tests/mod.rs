use std::collections::{BTreeMap, HashMap};
use std::path::PathBuf;

use crate::collect::resolver::ResolverTables;
use crate::artifact::import::{ArtifactCrateInterface, ArtifactExport};
use crate::hir::{
    AcceptedHirBlock as HirBlock, AcceptedHirFunction as HirFunction, AcceptedHirImpl as HirImpl,
    AcceptedHirTrait as HirTrait, HirImplOwner,
};
use crate::ids::{CrateId, DefId, LocalDefId};
use crate::types::{GenericParamDecl, GenericParamId, Type};

use super::*;

pub(crate) mod decoded_bodies;
use decoded_bodies::{extern_bodies_from_cross_crate_hir, ArtifactCrossCrateHir};

mod context;
mod extern_artifact_loading;
mod extern_crate_ref;
mod extern_store;

fn hir_function_with_id(
    id: DefId,
    name: &str,
    _qualified_name: Option<&str>,
    generic_params: &[&str],
) -> HirFunction {
    let generic_params = generic_params
        .iter()
        .enumerate()
        .map(|(index, name)| {
            GenericParamDecl::type_param(
                GenericParamId {
                    owner: id,
                    index: index as u32,
                },
                *name,
            )
        })
        .collect();

    HirFunction {
        id,
        name: name.to_string(),
        generic_params,
        generic_bounds: HashMap::new().into(),
        params: Vec::new(),
        ret_type: Type::I64,
        body: HirBlock {
            stmts: Vec::new(),
            ty: Type::I64,
        },
        is_curried: false,
        is_method: false,
        self_receiver: None,
        is_unsafe: false,
    }
}
