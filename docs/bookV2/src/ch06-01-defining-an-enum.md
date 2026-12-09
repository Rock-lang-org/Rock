# Defining an Enum

Suppose we are modeling traffic lights, which can only ever be red, yellow, or green. An enum captures that constraint directly in the type system:

```rock
enum Light
    Red
    Yellow
    Green
```

Each variant is listed indented under `enum Light`. To construct a value, qualify the variant with its enum name and `::`:

```rock
enum Light
    Red
    Yellow
    Green

main = !->
    current = Light::Green
    next = Light::Yellow
    // Both `current` and `next` have type `Light`
```

## Variants with Payloads

Rock enums become truly powerful when variants carry **data** (payloads). Each variant can carry different types and amounts of data, listed after the variant name:

```rock
enum Message
    Quit
    Move I64, I64
    Write String
    ChangeColor U8, U8, U8

main = !->
    m1 = Message::Quit
    m2 = Message::Move 10, 20
    m3 = Message::Write (String::from "hello")
    m4 = Message::ChangeColor 255, 128, 0
```

Look at how concise that is:

- `Quit` has no payload at all.
- `Move` carries two `I64` coordinates.
- `Write` owns a `String`.
- `ChangeColor` carries three `U8` RGB channels.

All four values share the **same type**, `Message`, so you can write a single function that accepts any `Message`.

Just like structs, enums can have `impl` blocks with `@`, `^@`, and `~@` methods, and an enum whose variants carry only `Copy` data can opt in with `impl Copy for MyEnum`.

## Importing Short Variant Names

By default, variants are written with their enum path (`Light::Green`). If you use a variant frequently, you can import it into the current scope with `>` so you can write its short name in both expressions and patterns:

```rock
enum Light
    Red
    Yellow
    Green

> Light::Green

main = !->
    signal = Green
    match signal
        Light::Red => "stop".println!
        Light::Yellow => "slow down".println!
        Green => "go".println!
```

## The `Option` Enum and Why Rock Has No `null`

Many languages have a `null` or `nil` value that can silently stand in for any object, leading to infamous null-pointer crashes at runtime. Rock does **not** have `null`. Instead, when a value might be absent, Rock uses the standard library's `Option` enum:

```rock
// Defined in the standard library (no need to write this yourself)
enum Option T
    Some T
    None
```

`Option`, `Some`, and `None` are all in the prelude, so you can use them directly without any imports:

```rock
main = !->
    some_number: Option I64 = Some 5
    some_char: Option Char = Some 'a'
    absent_number: Option I64 = None

    %println some_number == Some 5
    %println absent_number == None
```

Notice why `Option` is so much safer than `null`: an `Option I64` and an `I64` are **different types**. You cannot accidentally add `some_number + 1` until you explicitly unpack the `Option` and handle the `None` case.

To unpack an enum and inspect which variant you have, Rock gives us the `match` expression — let's look at it next.
