//! Memo of the structural type facts borrow checking asks about every local
//! and place, over and over. Answering one walks the type through nominal
//! layouts and projection outputs, so recomputing it per query dominates
//! borrow checking time.
//!
//! The cache is only active inside a [`TypeFactCacheScope`]. An answer depends
//! on the type context and backend contract it was computed against; the scope
//! is entered by `BorrowChecker::run`, which holds the whole program
//! borrowed, so neither can change while answers are cached. Outside a scope
//! every query is computed afresh.

use std::cell::RefCell;
use std::collections::HashMap;

use crate::ids::TypeId;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(super) enum TypeFact {
    TracksOrigin,
    ContainsPointer,
    ContainsReference,
    ContainsMutableReference,
    LivenessContainsReference,
}

type Answers = HashMap<(TypeId, TypeFact), bool>;

thread_local! {
    static ANSWERS: RefCell<Option<Answers>> = const { RefCell::new(None) };
}

/// Caches type facts until dropped; restores the enclosing scope's cache.
pub(super) struct TypeFactCacheScope {
    enclosing: Option<Answers>,
}

impl TypeFactCacheScope {
    pub(super) fn enter() -> Self {
        let enclosing = ANSWERS.with(|answers| answers.replace(Some(Answers::new())));
        Self { enclosing }
    }
}

impl Drop for TypeFactCacheScope {
    fn drop(&mut self) {
        let enclosing = self.enclosing.take();
        ANSWERS.with(|answers| *answers.borrow_mut() = enclosing);
    }
}

/// `fact` of `ty`, from the active scope's cache or from `compute`.
pub(super) fn cached_type_fact(ty: TypeId, fact: TypeFact, compute: impl FnOnce() -> bool) -> bool {
    let cached = ANSWERS.with(|answers| {
        answers
            .borrow()
            .as_ref()
            .map(|answers| answers.get(&(ty, fact)).copied())
    });
    match cached {
        None => compute(),
        Some(Some(answer)) => answer,
        Some(None) => {
            let answer = compute();
            ANSWERS.with(|answers| {
                if let Some(answers) = answers.borrow_mut().as_mut() {
                    answers.insert((ty, fact), answer);
                }
            });
            answer
        }
    }
}
