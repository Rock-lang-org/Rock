//! Shipped bodies built from decoded HIR, for tests that construct extern
//! crates in memory. They go through the same `ExternBodySource` path as the
//! encoded bodies of a loaded artifact.

use std::collections::BTreeMap;
use std::sync::Arc;

use crate::crate_system::{ExternBodySource, ExternCrateBodies};
use crate::hir::{AcceptedHirFunction, AcceptedHirImpl, AcceptedHirTrait};
use crate::ids::DefId;

#[derive(Debug, Clone, Default)]
pub(crate) struct ArtifactCrossCrateHir {
    pub(crate) generic_functions: BTreeMap<DefId, AcceptedHirFunction>,
    pub(crate) traits_with_defaults: BTreeMap<DefId, AcceptedHirTrait>,
    pub(crate) generic_impls: Vec<AcceptedHirImpl>,
}

#[derive(Debug)]
struct DecodedBodySource {
    functions: BTreeMap<DefId, AcceptedHirFunction>,
    impls: BTreeMap<DefId, AcceptedHirImpl>,
}

impl ExternBodySource for DecodedBodySource {
    fn decode_function(&self, id: DefId) -> Result<AcceptedHirFunction, String> {
        self.functions
            .get(&id)
            .cloned()
            .ok_or_else(|| format!("no test body for function {id:?}"))
    }

    fn decode_impl(&self, id: DefId) -> Result<AcceptedHirImpl, String> {
        self.impls
            .get(&id)
            .cloned()
            .ok_or_else(|| format!("no test body for impl {id:?}"))
    }
}

pub(crate) fn extern_bodies_from_cross_crate_hir(
    bundle: ArtifactCrossCrateHir,
) -> ExternCrateBodies {
    for (id, function) in &bundle.generic_functions {
        assert_eq!(
            *id, function.id,
            "generic body provider key must match payload ID"
        );
    }
    for (id, trait_def) in &bundle.traits_with_defaults {
        assert_eq!(
            *id, trait_def.id,
            "trait body provider key must match payload ID"
        );
    }
    let impls = bundle
        .generic_impls
        .into_iter()
        .map(|imp| (imp.id, imp))
        .collect::<BTreeMap<_, _>>();
    let source = DecodedBodySource {
        functions: bundle.generic_functions,
        impls,
    };
    ExternCrateBodies::encoded(
        source.functions.keys().copied().collect::<Vec<_>>(),
        source.impls.keys().copied().collect::<Vec<_>>(),
        bundle.traits_with_defaults,
        Arc::new(source),
    )
}
