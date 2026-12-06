//! Bounded constant arithmetic checking through selected method bodies.
//!
//! Local variables and ordinary function calls remain runtime values. A method
//! application is constant only when its operands and the selected pure body are
//! known; operator spellings and dependency profiles supply no arithmetic meaning.

mod evaluate;
mod mechanisms;
mod summarize;
mod summary;
mod validate;

pub(crate) use summarize::method_summaries;
pub use summary::{ArithmeticSummary, ArithmeticType};
pub(super) use validate::validate;

use std::collections::HashMap;

use crate::ids::HirLocalId;

#[derive(Debug, Clone, PartialEq)]
enum Constant {
    Integer(i128),
    Float(f64),
    Bool(bool),
    Ref(Box<Constant>),
    Tuple(Vec<Constant>),
}

type Environment = HashMap<HirLocalId, Constant>;
type Evaluation = Result<Option<Constant>, &'static str>;

/// A scalar operand or result of a `const` initializer's operator call.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum ConstScalar {
    Integer(i128),
    Float(f64),
    Bool(bool),
}

/// Runs the summary of a selected operator method on constant operands, as
/// `const` initializers do. `by_ref[i]` says whether parameter `i` takes a
/// shared reference. Overflow always fails here: an initializer has no
/// runtime to wrap at, so it is a compile error whatever the policy.
pub(crate) fn evaluate_operator_summary(
    summary: &ArithmeticSummary,
    args: &[(ConstScalar, bool)],
) -> Result<Option<ConstScalar>, &'static str> {
    let args = args
        .iter()
        .map(|(value, by_ref)| {
            let value = match value {
                ConstScalar::Integer(value) => Constant::Integer(*value),
                ConstScalar::Float(value) => Constant::Float(*value),
                ConstScalar::Bool(value) => Constant::Bool(*value),
            };
            if *by_ref {
                Constant::Ref(Box::new(value))
            } else {
                value
            }
        })
        .collect::<Vec<_>>();
    Ok(match summary.evaluate(&args, true)? {
        Some(Constant::Integer(value)) => Some(ConstScalar::Integer(value)),
        Some(Constant::Float(value)) => Some(ConstScalar::Float(value)),
        Some(Constant::Bool(value)) => Some(ConstScalar::Bool(value)),
        _ => None,
    })
}

/// `value` reduced to the range of the integer type `ty`, as an integer
/// cast does.
pub(crate) fn truncate_integer(value: i128, ty: &crate::types::Type) -> i128 {
    mechanisms::truncate(value, ty)
}

/// Bit width and signedness of an integer type.
pub(crate) fn integer_width(ty: &crate::types::Type) -> Option<(u32, bool)> {
    mechanisms::width(ty)
}

#[cfg(test)]
mod tests;
