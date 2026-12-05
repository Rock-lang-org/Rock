//! The orphan rule, after Rust's RFC 2451.
//!
//! `impl ForeignTrait A1..An for T0` is legal in crate C when some input type
//! `Ti` (target first, then the trait arguments in order) is local to C, and no
//! type parameter appears uncovered in `T0..Ti`. A parameter is uncovered when
//! it is reachable from the input type through fundamental wrappers only: `&`,
//! `&mut` and the `lang fundamental` types such as `Box`. Fundamental wrappers
//! are looked through for locality too: `&Local` and `Box Local` are local.

use super::*;

/// Why an impl of a foreign trait breaks the orphan rule.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum OrphanViolation {
    /// No input type is local.
    NoLocalType { has_trait_arguments: bool },
    /// A type parameter appears uncovered before the first local input type,
    /// or anywhere when there is none.
    UncoveredParameter {
        parameter: Box<Type>,
        first_local: Option<Box<Type>>,
    },
}

pub(super) struct OrphanChecker<'a> {
    pub(super) crate_id: CrateId,
    pub(super) fundamental: &'a HashSet<DefId>,
}

enum Input {
    Local,
    Uncovered(Type),
    Foreign,
}

impl OrphanChecker<'_> {
    pub(super) fn check(
        &self,
        trait_id: DefId,
        target: &CanonicalTarget,
        trait_args: &[Type],
    ) -> Result<(), OrphanViolation> {
        if trait_id.crate_id == self.crate_id {
            return Ok(());
        }
        let inputs = std::iter::once((self.classify_target(target), target_type(target)))
            .chain(trait_args.iter().map(|ty| (self.classify(ty), Some(ty))));
        let mut uncovered = None;
        for (input, ty) in inputs {
            match input {
                Input::Local => {
                    return match uncovered {
                        Some(parameter) => Err(OrphanViolation::UncoveredParameter {
                            parameter: Box::new(parameter),
                            first_local: ty.cloned().map(Box::new),
                        }),
                        None => Ok(()),
                    };
                }
                Input::Uncovered(parameter) => {
                    uncovered.get_or_insert(parameter);
                }
                Input::Foreign => {}
            }
        }
        Err(match uncovered {
            Some(parameter) => OrphanViolation::UncoveredParameter {
                parameter: Box::new(parameter),
                first_local: None,
            },
            None => OrphanViolation::NoLocalType {
                has_trait_arguments: !trait_args.is_empty(),
            },
        })
    }

    fn classify_target(&self, target: &CanonicalTarget) -> Input {
        match target {
            CanonicalTarget::Exact(ty) => self.classify(ty),
            // A constructor target has a concrete nominal head (checked by
            // `validate_constructor_header`), so it never leaves a parameter
            // uncovered; a slice family covers its element.
            CanonicalTarget::Constructor(ty) => match outer_nominal(ty) {
                Some(id) if id.crate_id == self.crate_id => Input::Local,
                _ => Input::Foreign,
            },
            CanonicalTarget::SliceFamily(_) => Input::Foreign,
        }
    }

    fn classify(&self, ty: &Type) -> Input {
        match ty {
            Type::Reference { inner, .. } => self.classify(inner),
            Type::Generic(_) | Type::Projection { .. } => Input::Uncovered(ty.clone()),
            _ => match outer_nominal(ty) {
                Some(id) if id.crate_id == self.crate_id => Input::Local,
                Some(id) if self.fundamental.contains(&id) => self.classify_all(nominal_args(ty)),
                Some(_) => Input::Foreign,
                // A constructor parameter applied to arguments (`F T`) may
                // become any type, like a bare parameter.
                None if matches!(ty, Type::Apply { .. }) => Input::Uncovered(ty.clone()),
                None => Input::Foreign,
            },
        }
    }

    fn classify_all<'t>(&self, args: impl IntoIterator<Item = &'t Type>) -> Input {
        let mut result = Input::Foreign;
        for arg in args {
            match self.classify(arg) {
                Input::Local => return Input::Local,
                Input::Uncovered(parameter) => {
                    if matches!(result, Input::Foreign) {
                        result = Input::Uncovered(parameter);
                    }
                }
                Input::Foreign => {}
            }
        }
        result
    }
}

fn target_type(target: &CanonicalTarget) -> Option<&Type> {
    match target {
        CanonicalTarget::Exact(ty) | CanonicalTarget::Constructor(ty) => Some(ty),
        CanonicalTarget::SliceFamily(_) => None,
    }
}

fn nominal_args(ty: &Type) -> Vec<&Type> {
    match ty {
        Type::Struct { args, .. } | Type::Enum { args, .. } => args.iter().collect(),
        Type::Apply { constructor, args } => {
            let mut all = nominal_args(constructor);
            all.extend(args);
            all
        }
        _ => Vec::new(),
    }
}
