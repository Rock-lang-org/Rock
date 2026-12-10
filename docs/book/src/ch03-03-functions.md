# Functions

Functions are the building blocks of every Rock program. You have already seen `main`, the entry point of an executable. Now let's look at how to define your own functions, pass arguments to them, and return values.

Rock's convention for function and binding names is `snake_case`, where all letters are lowercase and underscores separate words.

## Defining and Calling Functions

Define a function with `name = parameters -> body`:

```rock
add = left, right ->
    left + right

main = ->
    result = add 20, 22
    %println "result = ", result
```

Notice Rock's call syntax — this is one of the first things that looks different if you're coming from C-family languages:

- **Arguments follow the function name with a space and are separated by commas**: write `add 20, 22`, not `add(20, 22)`.
- Each argument can be a full expression, so `add 2 + 3, 4 * 5` passes `5` and `20` without extra parentheses.
- Use parentheses only when you need to group a nested call or override operator precedence — for example, `add (add 1, 2), 3`.

### Zero-Argument Functions

When a function takes no parameters, omit the parameter list before `->` (or `!->`), and call it with a trailing `!`:

```rock
greet = ->
    "Hello from greet!".println!

answer = -> 42

main = ->
    greet!
    %println "The answer is ", answer!
```

Why the `!`? Because in Rock, writing `answer` without `!` refers to the function *itself* as a value (which we'll use heavily in [Chapter 12](ch12-00-functional-rock.md)). Writing `answer!` tells Rock: "call `answer` with zero arguments right now."

## Type Signatures

Rock can often infer a function's parameter and return types from its body and how it is called. However, writing an explicit **type signature** right above the function documents your intent and lets the compiler check that the body matches the contract:

```rock
clamp: I64 -> I64 -> I64 -> I64
clamp = value, low, high ->
    match value
        v if v < low => low
        v if v > high => high
        v => v

main = ->
    %println clamp 120, 0, 100
```

Read `I64 -> I64 -> I64 -> I64` from left to right: the first three `I64`s are the parameter types (`value`, `low`, `high`), and the last `I64` is the return type.

## Statements and Expressions

Rock is an **expression-oriented** language. That means almost every construct — blocks, `if`, and `match` — evaluates to a value.

- A **statement** performs an action (like introducing a binding `x = 5`) and does not produce a value.
- An **expression** evaluates to a resulting value (like `5 + 6`, `add 1, 2`, or an indented block).

In a function defined with `->`, the **last expression** in the body is automatically its return value:

```rock
plus_one: I64 -> I64
plus_one = x ->
    next = x + 1
    next

main = ->
    %println plus_one 5
```

Because `next` is the last expression in `plus_one`, calling `plus_one 5` evaluates to `6`.

### Discarding a Trailing Value (`!->`)

When a function's final expression already evaluates to unit `()` (like `.println!` or `%println`), an ordinary `->` works cleanly. Sometimes, however, the final expression in a side-effecting function produces a value you intentionally want to discard (such as a `Result` or a numeric return value). Use `!->` instead of `->` to run the body, discard its final value, and return `()`:

```rock
log_and_discard: I64 -> ()
log_and_discard = value !->
    %println "Value is: ", value
    value + 1

main = ->
    log_and_discard 99
```

### Early Return

You can exit a function early with the `return` keyword:

```rock
abs_value: I64 -> I64
abs_value = n ->
    if n < 0
        return 0 - n
    n

main = ->
    %println (abs_value -7), " ", (abs_value 4)
```

Notice the parentheses around `(abs_value -7)` inside `%println`: because function calls consume comma-separated arguments, parenthesizing a call inside `%println` or `%format` keeps the following comma as a separator for `%println` rather than another argument to `abs_value`.

Most Rock functions simply let the final expression be the return value, using `return` only for early exits.
