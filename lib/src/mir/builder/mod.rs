mod array_patterns;
mod array_tail;
mod backend_contract;
mod blocks;
mod callables;
mod closure_state;
mod closures;
mod contract_layouts;
mod contract_types;
mod drop_flags;
mod drop_state;
mod emit;
mod entry;
mod expr;
mod function;
mod locals;
mod match_patterns;
mod move_tracking;
mod places;
mod projection_provider;
mod reference_origins;

use std::cell::RefCell;
use std::collections::{BTreeSet, HashMap, HashSet};
use std::rc::Rc;

use closure_state::ClosureState;
use drop_state::DropState;

use crate::hir::AcceptedHir;
use crate::ids::{DefId, InstanceId};
use crate::infer::solve::CopyOracle;
use crate::source_map::SemanticSourceMap;
use crate::type_context::TypeContext;
use crate::types::Type;

use super::{
    BasicBlock, BasicBlockId, Local, LocalDecl, MirFunctionId, MirOwnershipMetadata, Place,
};

type HirProgram = crate::hir::HirProgramFor<AcceptedHir>;
type HirFunction = crate::hir::HirFunctionFor<AcceptedHir>;
type HirImpl = crate::hir::HirImplFor<AcceptedHir>;
type HirBlock = crate::hir::HirBlockFor<AcceptedHir>;
type HirStmt = crate::hir::HirStmtFor<AcceptedHir>;
type HirExpr = crate::hir::HirExprFor<AcceptedHir>;
type HirExprKind = crate::hir::HirExprKindFor<AcceptedHir>;

pub struct MirBuilder<'a> {
    diagnostics: crate::diagnostic::Diagnostics,
    program: &'a HirProgram,
    type_context: &'a RefCell<TypeContext>,
    blocks: Vec<BasicBlock>,
    locals: Vec<LocalDecl>,
    current_block: Option<BasicBlockId>,
    var_map: HashMap<String, Local>,
    loop_stack: Vec<LoopTargets>,
    scope_locals: Vec<Vec<Local>>,
    drops: DropState,
    closures: ClosureState,
    current_function_id: Option<MirFunctionId>,
    current_function_name: Option<String>,
    // Per-program lookup tables, shared (not cloned) by every function and
    // closure builder of one program.
    callable_instances_by_def_id: Rc<HashMap<DefId, InstanceId>>,
    method_def_ids: Rc<HashSet<DefId>>,
    method_instance_receiver_modes: Rc<HashMap<InstanceId, Option<crate::types::ReceiverMode>>>,
    direct_drop_types: Rc<HashSet<Type>>,
    ownership: MirOwnershipMetadata,
    source_map: Option<&'a SemanticSourceMap>,
    current_source_owner: Option<DefId>,
    /// Copy answers shared by every builder of one program; see `needs_move`.
    copy_oracle: Rc<CopyOracle<'a, AcceptedHir>>,
    polymorphic_mode: bool,
    copy_generic_params: BTreeSet<crate::types::GenericParamId>,
}

#[derive(Debug, Clone, Copy)]
struct LoopTargets {
    break_target: BasicBlockId,
    continue_target: BasicBlockId,
    cleanup_depth: usize,
    /// Hidden by-value array temporary whose unvisited tail `break` must drop.
    owned_array: Option<Local>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum MatchScrutineeMode {
    ByValue,
    Borrowed,
}

impl<'a> MirBuilder<'a> {
    fn concrete_array_length(
        &mut self,
        len: crate::types::ArrayLen,
        span: Option<crate::lexer::Span>,
    ) -> Option<u64> {
        if let Some(value) = len.concrete() {
            return Some(value);
        }
        if self.polymorphic_mode {
            return None;
        }
        let message = format!("cannot lower non-concrete array length {len:?} to MIR");
        let diagnostic = match span {
            Some(span) => crate::diagnostic::Diagnostic::new(message, span),
            None => crate::diagnostic::Diagnostic::for_internal(message),
        }
        .with_code(crate::diagnostic::DiagnosticCode::Mono);
        self.diagnostics.push(diagnostic);
        self.current_block = None;
        None
    }

    fn lower_expr(&mut self, expr: &HirExpr, dest: Place) {
        self.lower_expr_with_context(expr, dest, false)
    }
}

#[cfg(test)]
mod tests;
