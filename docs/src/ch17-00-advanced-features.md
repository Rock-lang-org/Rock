# Advanced Features

By now, you know everything you need for day-to-day Rock development. In this chapter, we'll look at four powerful tools that you won't reach for every day, but that are indispensable when building libraries, domain-specific interfaces, or low-level systems code:

1. **Custom Operators** — declaring your own infix precedence, trait-backed operators, and compound assignment (`+=` through `>>=`).
2. **Declarative Macros** — generating repetitive declarations and expressions with `%name` macros.
3. **Unsafe Rock and Raw Pointers** — stepping outside the borrow checker's static guarantees when you need direct memory control, and wrapping unsafe code in safe abstractions.
4. **Foreign Function Interface (FFI)** — calling C libraries cleanly with `extern` and managing foreign memory with `Drop`.
