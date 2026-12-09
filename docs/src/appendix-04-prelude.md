# Appendix D: The Standard Library Prelude and Common Traits

Every Rock program (unless configured with `no_std = true`) automatically imports the items re-exported by `std/src/prelude.rk`:

## Types and Constructors

- `Option`, `Some`, `None`
- `Result`, `Ok`, `Err`
- `ControlFlow`, `Ordering`
- `String`, `Vec`, `HashMap`
- `Box`, `Arc`, `Mutex`, `MutexGuard`

## Common Traits

- **Formatting & Display**: `Show` (implemented for primitives, `&Str`, `String`, references, tuples, `Vec`, `HashMap`, `Option`, `Result`, `IoError`, `ThreadError`)
- **Memory & Ownership**: `Copy`, `Clone`, `Drop`, `Sized`, `Deref`, `DerefMut`
- **Comparison & Hashing**: `PartialEq`, `Eq`, `PartialOrd`, `Ord`, `Hash` (including tuples up to 16 elements and `Option`/`Result` equality)
- **Conversions**: `From`, `Into`, `TryFrom`, `TryInto`
- **Indexing & Operators**: `Index`, `IndexMut`, arithmetic/bitwise/assignment traits
- **Callables & Concurrency**: `Fn`, `FnMut`, `FnOnce`, `Send`, `Owned`
- **Functional & HKT**: `Functor`, `Bifunctor`, `Applicative`, `Monad`, `Foldable`, `RightFoldable`, `FoldableValue`, `Traversable`

## Macros and Functions

- `%format`, `%println`
- `|>`, `|>>`, `for_each`, `sizeof`, `fmap`, `bimap`, `pure`, `ap`, `bind`, `foldl`, `foldr`, `traverse`, `sequence`
- Common C math helpers (`sqrt`, `sin`, `cos`, `floor`, `ceil`, `round`, `pow`, etc.)
