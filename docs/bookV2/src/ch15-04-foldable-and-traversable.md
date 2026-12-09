# `Foldable`, `RightFoldable`, and `Traversable`

Two more standard higher-kinded traits make working with whole collections effortless: **folding** (reducing a structure into a single value) and **traversing** (running an effectful function on every element and collecting the results).

## Folding Left and Right

- **`Foldable`** (`foldl` and the operator `<&<`) reduces a structure from **left to right**, accumulating a result as it goes. Every `Foldable` also automatically powers `for..in` loops!
- **`RightFoldable`** (`foldr` and the operator `>&>`) reduces from **right to left** for structures that support reverse traversal (such as `Vec`, `Option`, and `Result`).

```rock
main = !->
    nums = Vec::from [1, 2, 3, 4]
    sum = nums <&< ((pair -> pair.0 + pair.1), 0)
    %println "sum = ", sum

    // Right fold: 1 - (2 - (3 - 0)) = 2
    right = Vec::from [1, 2, 3] >&> ((pair -> pair.0 - pair.1), 0)
    %println "right fold = ", right
```

## Traversing and Sequencing Effects (`Traversable`)

Suppose you have a `Vec &Str` of user inputs and you want to parse **every** string into an `I64` — succeeding with `Option (Vec I64)` only if *all* of them are valid numbers, or returning `None` if *any* fails.

`traverse` does exactly that in one call: it maps an effectful function (`A -> F B`) across a `Traversable` container (`T A`) and flips the result inside out to `F (T B)`:

```rock
parse_num: &Str -> Option I64
parse_num = text -> text.parse_i64!

main = !->
    good = Vec::from ["10", "20", "30"]
    bad = Vec::from ["10", "nope", "30"]

    %println traverse parse_num, good
    %println traverse parse_num, bad
```

The first call prints `Some([10, 20, 30])`; the second short-circuits on `"nope"` and prints `None`.

When you already have a container of wrapped values (like `Vec (Option I64)`) and just want to flip it into `Option (Vec I64)`, call `sequence` directly!

## Summary

Higher-kinded types (`Functor`, `Bifunctor`, `Applicative`, `Monad`, `do` notation, `Foldable`, `RightFoldable`, and `Traversable`) let you express rich, reusable functional abstractions directly in Rock's type system — without sacrificing static type safety or native speed.

In Part V, we'll wrap up with **Advanced Patterns** ([Chapter 16](ch16-00-patterns.md)), **Advanced Features** — custom operators, macros, `unsafe`, and FFI ([Chapter 17](ch17-00-advanced-features.md)) — and our **Final Project: Building a Multithreaded Web Server** from scratch ([Chapter 18](ch18-00-final-project.md))!
