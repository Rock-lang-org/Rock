# Partial Application and Functions as Values

Rock provides several concise ways to build new functions out of existing ones without writing boilerplate lambdas.

## Curried Functions (`~>`)

Defining a function with `~>` instead of `->` makes it **curried**: calling it with fewer arguments than it expects automatically returns a new function waiting for the remaining arguments:

```rock
add: I64 -> I64 -> I64
add = left, right ~> left + right

main = !->
    increment = add 1
    %println increment 41
    %println add 20, 22
```

Both partial application (`add 1`) and full application (`add 20, 22`) work seamlessly on the same function.

## Call Holes (`_`)

Even for ordinary `->` functions, putting `_` in any argument position creates a closure waiting for that argument. Multiple holes are filled from left to right:

```rock
combine: I64 -> I64 -> I64 -> I64
combine = first, middle, last -> first + middle + last

main = !->
    add_ends = combine 10, _, 30
    fill_middle = combine _, 5, _

    %println add_ends 2
    %println fill_middle 1, 9
```

`combine 10, _, 30` is equivalent to `middle -> combine 10, middle, 30`.

## Operator and Receiver Sections

For single-step operations, Rock supports two ultra-compact shorthands:

- **Operator sections** wrap a binary operator and one operand in parentheses: `(+ 2)` means `x -> x + 2`, and `(* 10)` means `x -> x * 10`.
- **Receiver sections** wrap a method call starting with `.` in parentheses: `(.len!)` means `x -> x.len!`, and `(!.println!)` is a unit-returning section meaning `x !-> x.println!`.

```rock
main = !->
    nums = Vec::from [1, 2, 3]
    plus_ten = nums.map (+ 10)
    for_each plus_ten, (!.println!)
```

## Methods as Values

Remember from [Chapter 1](ch01-00-getting-started.md) why zero-argument calls require `!`? Because omitting `!` gives you the method itself as a callable value (bound to its receiver):

```rock
struct Counter
    value: I64

impl Counter
    new: I64 -> Counter
    new = value -> Counter
        value: value

    @get: I64
    @get = -> self.value

main = !->
    counter = Counter::new 21
    read_it = counter.get
    %println read_it!, " ", counter.get!
```

## Enum Constructors as Functions

Payload-carrying enum variants are also first-class functions! You can pass a constructor directly anywhere a function is expected:

```rock
enum Token
    Number I64

main = !->
    raw = Vec::from [10, 20, 30]
    tokens = raw.map Token::Number
    %println "built ", tokens.len!, " tokens"
```

This works for multi-payload enum constructors as well.
