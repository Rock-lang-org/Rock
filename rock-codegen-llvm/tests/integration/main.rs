//! Integration tests for the Rock compiler
//!
//! These tests compile example .rk files and verify their output.

#[path = "../support/std_cache_key.rs"]
mod std_cache_key;

#[path = "../support/callable.rs"]
mod callable;
mod cfg;

mod support;
use support::{compile_and_run, compile_and_run_without_std, compile_should_fail};

mod array_for_moves;
mod arrays_slices;
mod borrowck;
mod closures;
mod const_generics;
mod const_generics_body_lengths;
mod const_items;
mod copy;
mod default_type_arguments;
mod destructuring;
mod do_notation;
mod drops;
mod enums;
mod field_method_names;
mod files;
mod fold_loops;
mod generic_associated_types;
mod generics_codegen;
mod hash_map;
mod hkt;
mod index_traits;
mod indexing;
mod integer_arithmetic;
mod io_net;
mod language_basics;
mod macros;
mod method_arity;
mod method_receivers;
mod modules;
mod operators;
mod option_result;
mod partial_type_annotations;
mod programs;
mod raw_pointers;
mod receiver_inference;
mod return_loans;
mod returns;
mod signatureless_inference;
mod static_method_paths;
mod std_cache;
mod std_conversions;
#[cfg(all(target_os = "linux", target_pointer_width = "64"))]
// Overrides POSIX libc calls with a C shim linked into the executable. The
// Windows backend calls the CRT and Winsock instead, which this shim does not
// model.
#[cfg(unix)]
mod std_discard_errors;
mod std_iteration;
mod string_methods;
mod structs;
mod thread_capture_diagnostics;
mod threads_sync;
mod trait_bounds;
mod trait_dispatch;
mod tuples;
mod try_protocol;
mod type_checking;
mod unsafe_callables;
mod unused_lints;
mod utf8_strings;
mod vec;
