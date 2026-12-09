# Data Pipelines

When you pass a value through several transformations in a row, nested calls read inside-out:

```text
// Hard to scan at a glance:
format_score (clamp (double raw), 0, 100)
```

Rock's standard prelude provides the **pipe operator** `|>`, which passes the value on the left as the argument to the function on the right so you can read data flow cleanly from top to bottom (or left to right):

```rock
double: I64 -> I64
double = n -> n * 2

clamp: I64 -> I64 -> I64 -> I64
clamp = value, low, high ->
    if value < low
    then low
    else if value > high
    then high
    else value

main = !->
    raw = 60
    raw
        |> double
        |> clamp _, 0, 100
        |> (+ 5)
        |> (!.println!)
```

Look how naturally every tool from this chapter snaps together:

1. `raw` (`60`) flows into `double` → `120`.
2. `120` flows into the call hole `clamp _, 0, 100` → `100`.
3. `100` flows into the operator section `(+ 5)` → `105`.
4. `105` flows into the receiver section `(!.println!)`, printing `105`.

## Mixing Operators and Method Stages

Multiline expressions in Rock can freely alternate between operators (like `|>`) and dotted method calls on indented continuation lines:

```rock
main = !->
    "  rock language  "
        .trim!
        .to_uppercase!
        |> (!.println!)
```

This prints `ROCK LANGUAGE`.

## Summary

Closures, currying, call holes, sections, enum constructors as functions, and `|>` pipelines let you express complex transformations clearly and concisely — with zero runtime overhead.

In Part IV, we'll go deeper into Rock's systems and abstraction capabilities: **Smart Pointers & Resource Management** ([Chapter 13](ch13-00-smart-pointers.md)), **Fearless Concurrency** ([Chapter 14](ch14-00-concurrency.md)), and Rock's signature **Higher-Kinded Types & `do` Notation** ([Chapter 15](ch15-00-higher-kinded-types.md))!
