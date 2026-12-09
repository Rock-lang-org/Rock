# The `match` Control Flow Construct

Rock's `match` expression compares a value against a series of *patterns* and runs the code associated with the first pattern that matches. Think of `match` like a coin-sorting machine: a value slides down a track and falls into the first slot that fits its shape.

## Matching Enum Variants

Here is a function that takes a `Coin` enum and returns its value in cents:

```rock
enum Coin
    Penny
    Nickel
    Dime
    Quarter

value_in_cents: Coin -> I64
value_in_cents = coin ->
    match coin
        Coin::Penny => 1
        Coin::Nickel => 5
        Coin::Dime => 10
        Coin::Quarter => 25

main = !->
    %println value_in_cents Coin::Dime
```

Each line under `match coin` is an **arm**: a pattern, followed by `=>`, followed by the expression to evaluate when that pattern matches. Multi-line arm bodies are indented underneath the `=>`:

```rock
enum Coin
    Penny
    Nickel
    Dime
    Quarter

value_in_cents: Coin -> I64
value_in_cents = coin ->
    match coin
        Coin::Penny =>
            "Lucky penny!".println!
            1
        Coin::Nickel => 5
        Coin::Dime => 10
        Coin::Quarter => 25

main = !->
    %println value_in_cents Coin::Penny
```

## Patterns That Bind to Values

When a variant carries a payload, a `match` arm can extract that payload into local bindings:

```rock
enum Shape
    Circle F64
    Rectangle F64, F64

describe_area: Shape -> F64
describe_area = shape ->
    match shape
        Shape::Circle radius => 3.14159 * radius * radius
        Shape::Rectangle width, height => width * height

main = !->
    %println describe_area (Shape::Circle 2.0)
    %println describe_area (Shape::Rectangle 3.0, 4.0)
```

This is also how we safely work with `Option`:

```rock
plus_one: Option I64 -> Option I64
plus_one = x ->
    match x
        Some i => Some (i + 1)
        None => None

main = !->
    six = plus_one (Some 5)
    none = plus_one None
    %println (six == Some 6), " ", (none == None)
```

## Catch-All Patterns, Wildcards, and Constants

You don't always want to list every possible value — especially when matching numbers. You can match literal values, compile-time `const` names, a catch-all binding, or the wildcard `_` (which matches anything and ignores the value):

```rock
const MAX_ROLL: I64 = 6

describe_roll: I64 -> &Str
describe_roll = roll ->
    match roll
        1 => "critical miss"
        MAX_ROLL => "critical hit!"
        _ => "ordinary roll"

main = !->
    %println describe_roll 1
    %println describe_roll 4
    %println describe_roll 6
```

Arms are tested **from top to bottom**, so always put specific patterns before a catch-all `_`.

## Match Guards

A *match guard* is an extra `if` condition attached to a `match` arm. The arm only matches when **both** the pattern fits and the guard evaluates to `true`:

```rock
classify: Option I64 -> &Str
classify = value ->
    match value
        Some n if n < 0 => "negative"
        Some 0 => "zero"
        Some n if n % 2 == 0 => "positive even"
        Some _ => "positive odd"
        None => "missing"

main = !->
    %println classify (Some -3)
    %println classify (Some 4)
    %println classify (Some 7)
    %println classify None
```

## Exhaustiveness Discipline

Always cover every possible variant (or include a deliberate catch-all `_` arm when appropriate). For `Bool` matches covering `true` and `false`, the compiler recognizes the match as exhaustive; for general enums, write every variant explicitly so adding a new variant later never silently falls through.

We'll return to patterns in [Chapter 16](ch16-00-patterns.md) for a deep dive into matching through references, destructuring borrowed tuples, and array/slice rest patterns.

## Summary

You now know how to model data with both **structs** and **enums**, and how to inspect enums safely with **`match`**. As your programs grow beyond a single file, you'll want to split them into modules and packages — which is exactly what we'll cover in [Chapter 7](ch07-00-packages-and-modules.md)!
