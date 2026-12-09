# Appendix E: Current Compiler Limitations and Stability Notes

Rock is an actively developed language (currently **v0.8.1**). While the core language, ownership model, standard library, and cross-platform releases (Linux, macOS, Windows) are tested end-to-end, keep these current compiler boundaries in mind:

- **Match exhaustiveness**: Unguarded `Bool` matches covering `true` and `false` are diagnosed as exhaustive; for general enums, the compiler does not yet diagnose every incomplete match, so list all variants deliberately or include a catch-all `_`.
- **Reassignment vs. `mut`**: Ordinary local reassignment currently works without `mut`, while mutable borrows (`&mut`), mutable receiver methods (`^@`), and compound assignment (`+=`) require `mut` on the first binding. Putting `mut` on an unannotated reassignment of an existing local is a compile-time error.
- **Declarative macros**: Flat repetition `$( ... )*` and `$name:ident`/`expr`/`ty` captures work across modules and crates; nested repetitions, compound type captures in `:ty`, and indentation-sensitive macro arguments remain unsupported.
- **Explicit lifetimes**: Borrow lifetimes are inferred via non-lexical lifetime analysis; explicit lifetime annotation syntax (`'a`) is not yet part of the surface language.
- **Open-ended ranges**: `start..` and `..end` work for slicing, not as unbounded `for..in` iterators.
- **Binary artifacts**: `.rkca` library artifacts are tied to the compiler and standard library version that built them; run `rock clean` after upgrading toolchains.
