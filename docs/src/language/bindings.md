# Bindings, Reassignment, and Mutability

A binding gives a value a name. Rock does not use a `let` keyword; an assignment-shaped statement introduces a local when the name has not been seen in the current scope.

```rock
main = !->
    answer = 42
    name = "Ada"
    %println answer, "\n", name
```

The compiler infers `answer` as `I64` and `name` as `&Str`. The names are available only after their declarations. `%println` joins its arguments and prints them, with `"\n"` separating `42` and `Ada` onto different lines; `!->` discards the trailing value and makes `main` return unit (`()`), which maps to process exit status `0`.

## Type annotations

Put an annotation after the name and before `=`:

```rock
main = !->
    answer: I64 = 42
    ratio: F64 = 0.75
    enabled: Bool = true
    %println answer, "\n", ratio, "\n", enabled
```

An annotation documents the intended type and gives inference an expected type. It is not a conversion: `0.75` already has a floating-point type in this example.

## Observed reassignment behavior

The current compiler permits a later assignment to an existing local without requiring `mut`:

```rock
main = !->
    count = 0
    count = count + 1
    count = count + 1
    count.println!
```

The first `count = 0` establishes the local. The next two assignments target that local and update its value. This is current observed behavior, not a promise that every future mutability rule will be identical.

`mut` is required where the operation explicitly requests a mutable place. A mutable borrow is the clearest example:

```rock
main = !->
    mut value = 1
    reference = &mut value
    *reference = 2
    value.println!
```

`value` must be marked `mut` because `&mut value` creates a mutable reference. The assignment through `*reference` changes the original place, so the output is `2`.

The same requirement applies to a mutable receiver method. `^@` marks a method that borrows its receiver mutably:

```rock
struct Counter
    < value: I64

impl Counter
    ^@increment = amount ->
        self.value = self.value + amount
        return

main = !->
    mut counter = Counter
        value: 3
    counter.increment 4
    counter.value.println!
```

`counter` is marked `mut` because `increment` needs a mutable receiver. The method changes the field from `3` to `7`. Ordinary reassignment and mutable borrowing are separate checks: the former currently works without `mut`, while the latter requires it.

Mutability belongs to the place where a name is first bound. Writing `mut counter = …` when `counter` is already a local is a reassignment, so the `mut` could not change anything; the compiler rejects it and points at the first binding, where `mut` should go. A type annotation, as in `mut counter: Counter = counter`, makes the statement a new binding that shadows the old one, and there `mut` applies.

## Reusing a name during a transformation

A parameter can be assigned a new value as a transformation step:

```rock
increment_and_print = value ->
    value = value + 1
    value.println!
    value

main = !->
    increment_and_print 4 .println!
```

The assignment changes the current value of `value`; it does not introduce a second parameter. Keeping the same name is useful when the old representation is no longer needed, but a new descriptive name is clearer when both values remain meaningful.

## Destructuring

A pattern on the left can bind several parts of a tuple:

```rock
main = !->
    pair = (10, "ten")
    (number, word) = pair
    %println number, "\n", word
```

`pair = (10, "ten")` creates the tuple. In `(number, word) = pair`, the pattern binds that tuple's first element to `number` and its second element to `word`. The pattern must have a shape compatible with the value.

Patterns can mark an individual binding as mutable. Here only `left` is marked `mut`; the plain reassignment shown would also work without that marker:

```rock
main = !->
    (mut left, right) = (1, 2)
    left = left + right
    left.println!
```

The output is `3`, while `right` remains `2`. The matching chapter shows how an enum pattern can both check a variant and bind its payloads.

Destructuring a reference to a tuple binds each element by reference instead of moving it out. A shared reference gives shared element references, and a mutable reference gives mutable ones:

```rock
main = !->
    mut pair = (1, 2)
    (left, right) = &mut pair
    *left = *left + 10
    *right = *right + 20
    %println pair.0, " ", pair.1
```

Here `left` has type `&mut I64` and points into `pair`, so writing through it changes the tuple, and the program prints `11 22`. While `left` or `right` is still used, `pair` stays borrowed, just as it would with an explicit `&mut pair.0`.

## Updating a field

A field path is also an assignment target. Declare the struct in the same module as the use:

```rock
struct Point
    < x: I64
    < y: I64

main = !->
    point = Point
        x: 1
        y: 2
    point.x = 5
    %println point.x, "\n", point.y
```

The first assignment constructs `point`; `point.x = 5` updates its existing field. Indexing and mutable receiver calls use the same general idea of selecting a place, but their trait and receiver contracts can impose additional requirements.

## Unit-valued functions

Some functions exist for effects and return `()`. A unit-arrow body uses `!->`:

```rock
log_value: I64 -> ()
log_value = value !->
    value.println!

main = !->
    log_value 9
```

A `!->` body evaluates every statement, including its trailing expression, then discards the trailing value and returns `()` automatically. Use an ordinary `->` body when the trailing value should become the function result.

## Constants

Use `const NAME: Type = value` for a named value computed at compile time.
Const names use `SCREAMING_CASE` and contain at least two characters. For
example, `BUFFER_SIZE` is a const name; `N` is reserved for implicit generic
parameters. Prefix a top-level declaration with `<` to export it.

An initializer can contain literals, arithmetic and bitwise operators,
casts, other constants, and struct, tuple, or array literals of those values.
The compiler rejects runtime calls and integer overflow in an initializer.
Use a const by name, without `!`. Each use supplies the value; the const
item itself has no address.

```rock
< const CAPACITY: U64 = 2 * 4
const EMPTY: U8 = 255

describe: U8 -> &Str
describe = tag ->
    match tag
        EMPTY => "empty"
        _ => "filled"

main = !->
    tags: [U8; CAPACITY] = [EMPTY; CAPACITY]
    %println (describe tags[0])
```

In a match pattern, a const matches its value. A plain const item whose
value is a non-negative integer can also be an array length or a const
generic argument.

An impl can define an associated const, and a trait can require one or
provide a default. In expressions, use `Type::NAME` or `T::NAME` when the
generic parameter `T` has the appropriate trait bound. Associated consts
cannot be used in array lengths or const generic arguments, even when the
owner is concrete. For example, `[U8; Meters::SIZE]` is invalid.

```rock
trait Units
    const SYMBOL: &Str
    const SCALE: I64 = 1

struct Meters
    < distance: I64

impl Units for Meters
    const SYMBOL: &Str = "m"

main = !->
    %println Meters::SYMBOL
    %println Meters::SCALE
```

## Common mistakes

- Saying that every assignment requires `mut`; plain reassignment currently does not.
- Forgetting `mut` before a value passed to `&mut` or a `^@` receiver.
- Adding `mut` to a later reassignment (`mut name = …` on an existing local) instead of to the first binding.
- Destructuring a tuple with the wrong number of elements.
- Using a field or enum name without declaring its containing type in the module.
