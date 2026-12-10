# Functional Rock: Closures, Currying, and Pipelines

Rock's design draws deeply from functional programming. Functions are ordinary values: you can store them in bindings, pass them as arguments, return them from other functions, and snap them together into readable pipelines — all while preserving Rock's ownership rules and zero-cost compilation.

In this chapter, we'll explore:

1. **Closures** — anonymous functions that capture variables from their surrounding scope, and the `Fn`, `FnMut`, and `FnOnce` traits.
2. **Partial Application and Functions as Values** — currying (`~>`), call holes (`_`), operator and receiver sections, methods as values, and enum constructors as functions.
3. **Data Pipelines** — chaining transformations cleanly from top to bottom with `|>`.
