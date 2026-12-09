# The Rock Programming Language — Book V2 Rewrite Plan

## 1. Why Rewrite: Diagnosis of the Current Book (`docs/src/`)

The current book (~8,600 lines across 36 files) grew alongside compiler features and now suffers from structural issues that hurt beginners:

1. **Premature concept dumps**: The very first language chapter (`language/bindings.md`) uses `%println` macros, `&mut` references, `*deref`, `struct`, `impl`, `^@` mutable receivers, `<` visibility, and tuple-reference destructuring — before any of those have been taught.
2. **Heavy repetition across chapters**:
   - Receiver modes (`@`, `^@`, `~@`) are re-explained in **six** places (`bindings`, `functions`, `structs`, `ownership`, `references`, `traits`).
   - Unit-returning functions (`!->`) are re-explained in `introduction`, `hello-rock`, `bindings`, and `functions`.
   - Patterns and destructuring are split across `bindings`, `control-flow`, `enums-and-patterns`, and `references`.
   - Generics, trait bounds, and associated types overlap heavily between `generics` and `traits`.
   - Functional operators (`|>`, `<$>`, `<*>`, `>>-`) and partial application (currying, call holes, sections) are split across `functions`, `operators`, `function-values`, `error-handling`, `higher-kinded-types`, and `prelude`.
   - Slices and `Vec T` appear in `arrays-slices-tuples` (before ownership!) and again in `std/collections`.
3. **Ownership arrives too late**: Structs, enums, arrays, slices, and vectors are taught before ownership and borrowing, forcing early chapters to either hand-wave `&Str` / `String` / `mut` or prematurely explain borrowing.
4. **Outdated or missing features (v0.7.2–v0.8.1)**:
   - The old book still claims Rock has no user-defined `Copy` trait (explicit `impl Copy` and structural array `Copy` shipped in v0.7.3).
   - Newer features are missing or under-documented: compile-time `const` items & associated constants, the reworked SwissTable `HashMap` API (`remove`, `get_mut`, `get_or_insert`, `iter`, `keys`, `values`, `for` loops), `rock check`, `rock format`, `rock expand`, pinned GitHub dependencies, module-level `cfg` blocks & `--target`, `extern "symbol" name`, `TryFrom`/`TryInto`, `Bifunctor` (`<!>`), `RightFoldable` (`<&<`, `>&>`), payload enum constructors as function values, `where` clauses on concrete types, const generic defaults, `T::Assoc` in signatures, and cross-platform Windows/macOS/Linux installation.
5. **Reference-manual tone**: Many sections read like a compiler specification and end with defensive "Current Limitations" blocks that interrupt learning.

---

## 2. Core Pedagogical Principles (The Rust Book Approach)

Book V2 will follow the structure and voice of *The Rust Programming Language*, adapted to Rock's unique strengths:

- **Strict dependency order**: Every chapter only uses concepts already introduced. The sole exception is Chapter 2 (the interactive Guessing Game), which intentionally gives a taste of several features while promising "we'll cover this in detail in Chapter X."
- **Single source of truth (no repetition)**: Every language concept has **one** canonical home. Later chapters use it freely and link back if needed, without re-explaining it.
- **Narrative & incremental**: Start with *why* a feature exists, write a small motivating program, evolve it step by step, and show real compiler errors (`compile-fail`) where helpful so readers learn to read diagnostics with confidence.
- **Concept chapters interleaved with project chapters**: Balance theory with three hands-on projects (Ch. 2 Guessing Game, Ch. 11 CLI I/O tool, Ch. 18 multithreaded HTTP server from scratch + `rock_http` exercise).
- **Clean separation of reference material**: Syntax tables, operator precedence, full CLI/editor setup, prelude listings, and compiler limitations live in **Appendixes**, keeping the main chapters focused and welcoming.
- **100% compiler-verified examples**: Every Rock code block in `bookV2` will be compiled (or verified as an expected `compile-fail`) against `rockc` and highlighted with `tree-sitter-rock`.

---

## 3. Proposed Table of Contents

### Front Matter
- **Title Page**
- **Introduction**: Who Rock is for, what makes Rock distinct (indentation-based blocks, ownership without GC, first-class functional abstractions), how to read this book.

---

### Part I: Foundations

#### Chapter 1: Getting Started
- **1.1 Installation** — Installing `rock` / `rockup` on Linux, macOS, and Windows (PowerShell); prerequisites (source builds and version pinning deferred to Appendix C).
- **1.2 Hello, Rock!** — First standalone program, `main = !->`, `%println` (introduced simply as a built-in printing tool), indentation blocks, compiling & running.
- **1.3 Hello, `rock`!** — Creating a project with `rock new`, `rock.toml`, `rock check`, `rock build`, `rock run` (debug vs. release), and `rock format`.

#### Chapter 2: Programming a Guessing Game
- A complete, interactive CLI **Guessing Game** built incrementally:
  - Setting up a new project with `rock new guessing_game`
  - Reading a guess from standard input (`std::io`)
  - Parsing text into a number (`std::num::parse`) and handling invalid input
  - Comparing the guess to a secret number with `match`
  - Looping until the user wins (with `loop`, `break`, `continue`)
  - Explicitly teasing concepts that Chapters 3–9 will explain in depth.

#### Chapter 3: Common Programming Concepts
*Only primitives, basic bindings, functions, and control flow. Zero structs, zero `impl`, zero `&mut`, zero macros beyond `%println`.*
- **3.1 Bindings, Mutability, and Constants** — `name = value`, shadowing vs. reassignment, `mut` (including why `mut` belongs on the first binding), type annotations, compile-time `const` items (expressions, casts, literals).
- **3.2 Data Types** — Scalar types (`I8`–`I64`, `U8`–`U64` including full-range `U64`, `F32`, `F64`, `Bool`, `Char`), integer overflow behavior (traps in debug, wraps in release), casts, compound types: tuples `(A, B)` (including nested indexing `pair.1.0`) and fixed-size arrays `[T; N]` (including indexing and `const` lengths).
- **3.3 Functions** — `name = params -> body`, space-and-comma call syntax, zero-arg `!` calls, statements vs. expressions, `!->` unit functions, explicit `return`, optional type signatures.
- **3.4 Comments** — `//` and `/* ... */`.
- **3.5 Control Flow** — `if`/`then`/`else` as expressions, `loop` (with `break`/`continue`), `while`, `for..in` with ranges (`..`, `..=`).

#### Chapter 4: Understanding Ownership
*Introduced early — right after basics — so every subsequent chapter builds on a solid mental model.*
- **4.1 What Is Ownership?** — Stack vs. heap, copyable types (`Copy` primitives, structural `Copy` for arrays, explicit `impl Copy` for simple user types), owned values (`String`), move semantics, explicit `.clone!`, scope and automatic cleanup (`Drop` previewed conceptually).
- **4.2 References and Borrowing** — Shared references `&T`, mutable references `&mut T`, dereferencing `*`, borrowing rules (aliasing vs. mutation), reborrowing (including compact `&^*ptr`), preventing dangling references.
- **4.3 The Slice Type** — Borrowed views `&[T]` and `&Str`, string literals as `&Str`, range slicing and UTF-8 boundary safety.

---

### Part II: Structuring Data and Programs

#### Chapter 5: Using Structs to Structure Related Data
- **5.1 Defining and Instantiating Structs** — Named fields, field updates, ownership of struct fields, compile-time `const` structs.
- **5.2 An Example Program Using Structs** — Refactoring a small geometry/rectangle program from primitives → tuples → structs (and printing with `Show`).
- **5.3 Method Syntax and Receiver Contracts** — `impl` blocks, associated functions (`Type::new`), field vs. method disambiguation (`self.size` vs. `self.size!`), and the **single canonical explanation** of `@` (shared borrow), `^@` (mutable borrow), and `~@` (consuming move).

#### Chapter 6: Enums and Pattern Matching
- **6.1 Defining an Enum** — Variants with and without payloads, qualified paths (`Enum::Variant`) vs. imported short names, introducing `Option T` (`Some` / `None`) as a motivating example, equality on `Option`/`Result` and tuples.
- **6.2 The `match` Control Flow Construct** — Matching variants, constants in patterns, binding payloads, wildcards `_`, match guards, exhaustiveness discipline.

#### Chapter 7: Managing Growing Projects with Packages and Modules
- **7.1 Packages and `rock.toml`** — Binary and library targets (`[lib]`, `[[bin]]`), path dependencies, and **pinned GitHub dependencies**.
- **7.2 Defining Modules to Control Scope and Privacy** — File-backed and directory `mod`s, `<` for exporting items and struct fields.
- **7.3 Bringing Paths into Scope with `>`** — Imports, globs, explicit imports taking precedence, re-exporting with `<`, module-level `cfg` blocks & `--target`, and compiler lints (`unused_variables`, `unused_imports`, `dead_code`).

#### Chapter 8: Common Collections
- **8.1 Storing Lists of Values with `Vec T`** — Creating, pushing, indexing, `Vec::from` / `.into!`, mapping methods on arrays/slices/vectors, iterating (borrowing vs. consuming).
- **8.2 Storing UTF-8 Text with `String`** — `String` vs. `&Str` in practice, concatenation, bytes vs. Unicode scalars (`chars!`), `Char` helpers, parsing numbers (`std::num::parse`), common string methods.
- **8.3 Storing Keys and Values with `HashMap K, V`** — Inserting (replaced values), `get`/`get_mut`/`get_or_insert`/`get_or_insert_with`, `remove`/`retain`, iterating (`iter`, `keys`, `values`, borrowing & consuming `for` loops), tuple keys (`Eq`/`Hash`), `Clone` and `Show`.

#### Chapter 9: Error Handling
- **9.1 Recoverable Errors with `Result T, E`** — `Ok` and `Err`, matching results, designing concrete domain error enums (with `Show`), fallible conversions (`TryFrom` / `TryInto` alongside `From` / `Into`).
- **9.2 Propagating Errors with `?`** — How `?` works on `Result` and `Option`, chaining fallible steps cleanly.
- **9.3 Transforming Fallible Values** — Core combinators (`map`, `and_then`, etc.), `ControlFlow`, and when to choose `match`, `?`, or combinators.

---

### Part III: Abstraction and Functional Rock

#### Chapter 10: Generic Types, Traits, and Bounds
*Unified chapter — eliminates the overlap between old `generics.md` and `traits.md`.*
- **10.1 Generic Data Types and Functions** — Type parameters (`Pair A, B`), default type arguments (`{B = A}`), type aliases, const array-length parameters (`N: usize`) and const generic defaults, signatureless generic functions, and implicit single-letter generic scope rules.
- **10.2 Traits: Defining Shared Behavior** — Declaring traits, implementing traits for types, default methods, **associated constants** on traits and impls (`Type::NAME`, `T::NAME`), inherent vs. trait disambiguation (`Owner::Trait::name`), and the orphan rule.
- **10.3 Trait Bounds and Associated Types** — `where T: Trait` (including concrete-type bounds like `where String: From T`), generic `impl` blocks, associated types (`T::Assoc` in signatures and impl headers), calling trait methods through references.

#### Chapter 11: An I/O Project — Building a Command-Line Tool
*Rock's counterpart to Rust Book's `minigrep`: ties together Chapters 1–10.*
- **11.1 Accepting Command-Line Arguments** (`std::env`)
- **11.2 Reading a File** (`std::io::fs`, `Read`/`Write` traits, `|>>` stream copy)
- **11.3 Refactoring into Library and Binary** (error handling with `Result` + `?`, clean module boundaries)
- **11.4 Searching and Formatting Output** (slices, collections, `%format` / `%println`)

#### Chapter 12: Functional Rock — Closures, Currying, and Pipelines
- **12.1 Closures: Anonymous Functions That Capture Their Environment** — Lambda syntax, capture ownership (borrowed vs. owned captures), `Fn`, `FnMut`, `FnOnce` bounds.
- **12.2 Partial Application and Functions as Values** — Curried functions (`~>`), call holes (`_`), operator sections, receiver sections (`.method`), methods as values, and **payload enum constructors as function values**.
- **12.3 Data Pipelines** — The pipe operator `|>`, multiline expressions alternating operator and method stages, writing readable data-transformation chains.

---

### Part IV: Memory, Concurrency, and Higher-Level Abstractions

#### Chapter 13: Smart Pointers and Resource Management
- **13.1 Using `Box T` to Point to Data on the Heap** — Recursive types, heap indirection, querying sizes.
- **13.2 Treating Smart Pointers Like Regular References with `Deref`**
- **13.3 Running Code on Cleanup with `Drop`** — Deterministic RAII cleanup, drop order, drops of discarded values.
- **13.4 Reference-Counted Sharing with `Arc T`** — Shared ownership across boundaries.

#### Chapter 14: Fearless Concurrency
- **14.1 Using Threads to Run Code Simultaneously** — Spawning, joining, detached tasks, owned captures and `Send`.
- **14.2 Shared-State Concurrency** — `Mutex T`, `Arc (Mutex T)`, `MutexGuard` lifetimes, `try_lock!`.
- **14.3 Atomics and Scheduling Helpers** — Lock-free counters and basic coordination.

#### Chapter 15: Higher-Kinded Types and Functional Abstractions
*Rock's signature feature beyond Rust — taught gently with concrete motivation.*
- **15.1 Type Constructors and Kinds** — What `F _` means, constructor sections like `Result _, E`.
- **15.2 `Functor`, `Bifunctor`, `Applicative`, and `Monad`** — Lifting (`<$>`), `bimap` (`<!>`), combining contexts (`<*>`), sequencing (`>>-` / `bind`).
- **15.3 Flat Sequencing with `do` Notation** — Writing monadic code cleanly with `<-` binds, comparing `do` vs. `?`.
- **15.4 `Foldable`, `RightFoldable`, and `Traversable`** — Left/right folds (`foldl`, `foldr`, `<&<`, `>&>`) and traversing/sequencing effects across collections.

---

### Part V: Mastery and Systems Programming

#### Chapter 16: Patterns and Matching (Deep Dive)
*Consolidates all advanced pattern rules in one place.*
- **16.1 All the Places Patterns Can Be Used** — Bindings, `match` arms, `for` loops, function parameters.
- **16.2 Matching Through References and Destructuring** — Borrowed payloads, `&`/`&mut` tuple destructuring, mutable pattern bindings.
- **16.3 Arrays, Slices, and Rest Patterns** — Fixed-length, prefix/suffix, and `..` rest patterns.

#### Chapter 17: Advanced Features
- **17.1 Custom Operators** — Declaring precedence, trait-backed operators, unary operators, compound assignment operators (`+=` through `>>=`, including indexed places via `IndexMut`), avoiding operator collisions.
- **17.2 Declarative Macros** — Defining `%` macros, `$name:ident`/`expr`/`ty` captures, `$(...)*` repetition, inspecting expansions with `rock expand`, exporting/importing macros across crates.
- **17.3 Unsafe Rock and Raw Pointers** — `*T`, `unsafe` functions/blocks, pointer casts, building safe abstractions over unsafe code.
- **17.4 Foreign Function Interface (FFI)** — Calling C functions, `extern "symbol" name` link names, C strings, ABI-compatible types, owning foreign allocations with `Drop`.

#### Chapter 18: Final Project — Building a Multithreaded Web Server
*Built from scratch on `std::io::net` TCP + threads, followed by a `rock_http` exercise.*
- **18.1 Networking Foundations** — Addresses, `TcpListener`, `TcpStream`, partial reads & complete writes.
- **18.2 Building a Single-Threaded HTTP Server** — Parsing requests, routing, formatting HTTP responses, protocol limits.
- **18.3 Turning It into a Multithreaded Server** — Serving connections concurrently with threads, shared state, and clean shutdown.
- **18.4 Going Further: Rebuilding with `rock_http`** — A short hands-on exercise showing how to replace the hand-rolled HTTP layer with the `rock_http` package dependency.

---

### Appendixes (Reference Material)
- **Appendix A: Syntax and Keywords Quick Reference**
- **Appendix B: Standard Operators and Precedence**
- **Appendix C: Tooling, Editor Setup, and Reading Diagnostics** (`rock new/check/build/run/format/expand/clean`, `--target`, lint flags `-A`/`-W`/`-D`, `ROCK_FUSE_LD`, `ROCK_TIME_PHASES`, `rockup`, `rock-lsp` inferred type hints, Neovim, `no_std`, building from source)
- **Appendix D: The Standard Library Prelude and Common Traits** (`Show`, `Clone`, `Copy`, `Eq`/`Ord`, `Hash`, `From`/`Into`/`TryFrom`/`TryInto`, `Index`/`IndexMut`, `%format`/`%println`, `|>>`)
- **Appendix E: Current Compiler Limitations and Stability Notes**

---

## 4. Single-Home Concept Registry

To prevent drift and repetition during writing, each concept is owned by **exactly one** chapter:

| Concept | Canonical Home | Earlier Chapters May... |
| --- | --- | --- |
| Bindings, `mut`, shadowing, `const` | Ch. 3.1 | Use simple `x = 5` in Ch. 1–2 |
| Space/comma calls, `!`, `->`, `!->` | Ch. 3.3 | Use `main = !->` & `%println` in Ch. 1–2 |
| Ownership, moves, `Copy`, `Clone` | Ch. 4.1 | Use primitives only in Ch. 3 |
| `&T`, `&mut T`, `*`, `&^*ptr`, borrow rules | Ch. 4.2 | Not use references before Ch. 4 |
| `&Str`, `&[T]` slices | Ch. 4.3 | Use string literals without explaining `&Str` in Ch. 1–3 |
| `struct`, `impl`, `@` / `^@` / `~@` | Ch. 5.1 & 5.3 | Not define structs or methods before Ch. 5 |
| `enum`, `Option`, `match`, guards | Ch. 6 | Preview `match` only in Ch. 2 |
| `mod`, `<`, `>`, `rock.toml`, GitHub deps, `cfg`, lints | Ch. 7 | Single-file programs in Ch. 1–6 |
| `Vec T`, `String`, `HashMap K, V`, `std::num::parse` | Ch. 8 | Introduce `String::from` minimally in Ch. 4.1; `parse` previewed in Ch. 2 |
| `Result T, E`, `?`, `TryFrom`/`TryInto`, `ControlFlow` | Ch. 9 | Preview `Result` matching only in Ch. 2 |
| Generics, `N: usize`, traits, assoc. consts/types, `where`, orphan rule | Ch. 10 | Use built-in generic types (`Option`, `Vec`) concretely in Ch. 6–9 |
| Closures, `Fn*`, `~>`, `_` holes, sections, enum ctors as fns, `\|>` | Ch. 12 | Not use lambdas or currying before Ch. 12 |
| `Box`, `Deref`, `Drop`, `Arc` | Ch. 13 | Mention automatic cleanup conceptually in Ch. 4.1 |
| Threads, `Send`, `Mutex`, atomics | Ch. 14 | Single-threaded programs in Ch. 1–13 |
| HKT (`F _`), `Functor`/`Bifunctor`/`Monad`, `do`, `RightFoldable` | Ch. 15 | Not use HKT or `do` before Ch. 15 |
| Advanced patterns (ref/slice/rest) | Ch. 16 | Basic variant/tuple/const patterns in Ch. 3 & 6 |
| Custom & compound-assign operators, `%` macros, `unsafe`, FFI | Ch. 17 | Treat `%println`/`%format` as built-in helpers earlier |

---

## 5. Build, Verification, and Rollout Workflow

1. **Isolated directory**: `docs/bookV2/` contains its own `book.toml` and `src/` while reusing `../checks/rock-highlight.cjs` and `../theme/rock.css`, so the existing book in `docs/src/` stays untouched until V2 is ready.
2. **Compiler verification from day one**: Every chapter's code fences are checked with `rockc` (extending or parameterizing `docs/checks/compile-examples.cjs` to support `bookV2`), including intentional `<!-- compile-fail: ... -->` blocks that teach real diagnostics.
3. **Phased authoring & review**:
   - **Phase 1**: Scaffold `docs/bookV2/book.toml`, `SUMMARY.md`, and write Front Matter + Part I (Ch. 1–4). Verify `mdbook build` & compile all examples.
   - **Phase 2**: Part II (Ch. 5–9).
   - **Phase 3**: Part III (Ch. 10–12, including the CLI I/O project).
   - **Phase 4**: Part IV (Ch. 13–15).
   - **Phase 5**: Part V (Ch. 16–18, including the from-scratch HTTP server + `rock_http` exercise) + Appendixes A–E.
   - **Phase 6**: Full editorial pass (consistency, cross-links, repetition audit), `mdbook build`, `verify-book.cjs`, and swap into `docs/src/` when approved.
