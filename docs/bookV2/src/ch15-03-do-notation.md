# Flat Sequencing with `do` Notation

When several monadic steps depend on earlier results, `do` notation lets you write them top-to-bottom like ordinary bindings instead of nesting `bind` callbacks.

## Writing a `do` Block

Inside an indented `do` block:

- `name <- expr` unwraps a successful value from `expr` via `bind` and makes `name` available to the rest of the block.
- `_ <- expr` sequences `expr` and discards its payload.
- `name = expr` is an ordinary local binding.
- The final expression is the block's result (often wrapped with `pure`).

```rock
positive: I64 -> Result I64, &Str
positive = n ->
    if n < 0 then Err "negative" else Ok n

sum_positive: I64 -> I64 -> Result I64, &Str
sum_positive = left, right -> do
    a <- positive left
    b <- positive right
    total = a + b
    pure total

main = !->
    %println sum_positive 16, 26
    %println sum_positive -1, 26
```

This prints `Ok(42)` and `Err("negative")`. The exact same `do` syntax works for `Option`, `Vec`, or any custom type that implements `Monad` (or any custom `bind` function in scope!).

## How `do` Relates to `?`

You might wonder when to use `do` versus `?` (from Chapter 9):

- **`?`** works inside any ordinary function body returning `Result` or `Option` (or a `Try` type) and integrates naturally with `if`, `while`, `for`, `break`, and `return`.
- **`do`** is a self-contained expression that desugars directly to calls to `bind`, so it works for **any** `Monad` (including `Vec`, parsers, or custom monadic types) — not just early-returning error carriers.

Inside a `do` block, use `<-` instead of `?` and let the final expression return the value rather than using `return`, `break`, or `continue`.
