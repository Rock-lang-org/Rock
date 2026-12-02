//! Dataflow analyses for borrow checking.

pub mod init;
pub mod loans;

pub use init::{InitError, InitMap, InitializationAnalysis};
pub use loans::{LoanAnalysis, LoanKind, LoanState, LoanTable};
#[cfg(test)]
pub use loans::LoanData;
