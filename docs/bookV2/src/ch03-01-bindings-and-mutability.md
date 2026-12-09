# Bindings, Mutability, and Constants

A *binding* gives a value a name so you can refer to it later. Unlike some languages, Rock does not require a `let` or `var` keyword: writing `name = value` introduces a new local binding when `name` does not already exist in the current scope.

```rock
main = !->
    x = 5
    %println "The value of x is: ", x
```

Here, Rock infers that `x` has type `I64` (a 64-bit signed integer). The name `x` is in scope from that line until the end of the enclosing block.

## Type Annotations

Most of the time, Rock's type inference figures out the type of a binding from its value and how you use it. When you want to be explicit — either for clarity or to tell the compiler which type you intend — put `: Type` after the name and before `=`:

```rock
main = !->
    answer: I64 = 42
    ratio: F64 = 0.75
    enabled: Bool = true
    %println answer, " ", ratio, " ", enabled
```

An annotation checks that the value matches the type you wrote; it does not convert between types.

## Reassignment and `mut`

If you assign to a local name that already exists in the current scope, Rock updates that binding's value (preserving its type):

```rock
main = !->
    count = 0
    count = count + 1
    count = count + 1
    %println "count = ", count
```

This prints `count = 2`.

When an operation needs explicit mutable access to a binding's storage — such as taking a mutable reference ([Chapter 4](ch04-00-understanding-ownership.md)) or calling a mutating method ([Chapter 5](ch05-00-structs.md)) — you declare the binding with `mut`:

```rock
main = !->
    mut total = 10
    total = total + 5
    %println "total = ", total
```

Mutability belongs to the place where a name is **first** bound. Writing `mut` on an unannotated reassignment of an existing local is a compile-time error:

<!-- compile-fail: mut -->
```rock
main = !->
    total = 10
    mut total = 20
    total.println!
```

If you need `total` to be mutable, put `mut` on the first `total = 10` line.

## Shadowing

You can introduce a brand-new binding with the same name as an earlier one by giving it an explicit type annotation. This is called *shadowing*: the new binding hides the previous one and is free to have a completely different type or mutability:

```rock
main = !->
    spaces = "   "
    spaces: I64 = spaces.len!
    %println "Number of spaces: ", spaces
```

First, `spaces` is a text value (`"   "`). On the next line, `spaces: I64 = spaces.len!` creates a new `I64` binding with the same name, sparing us from inventing names like `spaces_str` and `spaces_num`.

Local bindings also shadow top-level items of the same name rather than reassigning them.

## Constants

Like bindings, *constants* are values bound to a name, but with three key differences:

1. They are declared with the `const` keyword and **must** include a type annotation.
2. They are always immutable — you cannot use `mut` with `const`.
3. Their value must be computable at **compile time** (from literals, arithmetic and bitwise operators, casts, other constants, and composite literals), not from a runtime function call.

Rock's convention for constants is `SCREAMING_SNAKE_CASE`:

```rock
const SECONDS_PER_MINUTE: I64 = 60
const THREE_HOURS_IN_SECONDS: I64 = SECONDS_PER_MINUTE * 60 * 3

main = !->
    %println "Three hours is ", THREE_HOURS_IN_SECONDS, " seconds."
```

Because constants are evaluated at compile time, you can also use them anywhere a compile-time value is required — such as the length of a fixed-size array (covered next) or a `match` pattern ([Chapter 6](ch06-00-enums.md)).
