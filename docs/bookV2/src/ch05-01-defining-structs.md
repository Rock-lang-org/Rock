# Defining and Instantiating Structs

Structs are similar to tuples in that they hold multiple values that can have different types. Unlike tuples, every piece of data in a struct has a **name**, so you never have to remember whether `.0` is the width or the height.

## Declaring and Instantiating a Struct

Use the `struct` keyword followed by a `PascalCase` name, then indent each field as `< name: Type`. In Rock, fields are **private to the struct's own `impl` block by default** — prefixing a field with `<` makes it constructible and readable from outside `impl` (including in `main`):

```rock
struct User
    < username: String
    < email: String
    < sign_in_count: I64
    < active: Bool

main = !->
    user1 = User
        username: String::from "ada"
        email: String::from "ada@example.com"
        sign_in_count: 1
        active: true

    %println user1.username, " (", user1.email, ")"
```

To create an instance of a struct, write the struct's name followed by indented `field: value` lines. You read a field with dot notation: `user1.username`.

### Updating Fields

To change a field on an existing struct instance, assign to `instance.field`. When the struct will be mutated through a reference or a mutating method, declare the binding with `mut`:

```rock
struct User
    < username: String
    < email: String
    < sign_in_count: I64
    < active: Bool

main = !->
    mut user = User
        username: String::from "ada"
        email: String::from "ada@example.com"
        sign_in_count: 1
        active: true

    user.email = String::from "ada@rock-lang.org"
    user.sign_in_count = user.sign_in_count + 1
    %println user.email, " — sign-ins: ", user.sign_in_count
```

Note that mutability applies to the **entire** struct binding; Rock does not mark individual fields as `mut`.

## Ownership of Struct Data

In `User`, we used the owned `String` type rather than `&Str`. That was a deliberate choice: we want each `User` instance to **own** all of its data so its strings remain valid for as long as the `User` itself exists.

When a `User` goes out of scope, Rock automatically drops every owned field inside it (`username` and `email`).

If all of a struct's fields are `Copy` (for example, `I64` or `F64`), you can opt the struct into `Copy` so it copies instead of moving (we'll see trait implementations in detail in [Chapter 10](ch10-00-generics-and-traits.md)):

```rock
struct Point
    < x: I64
    < y: I64

impl Copy for Point

main = !->
    p1 = Point
        x: 3
        y: 4
    p2 = p1
    %println p1.x, ", ", p2.y
```

Structs whose fields are compile-time constants can also be used inside `const` declarations:

```rock
struct Point
    < x: I64
    < y: I64

const ORIGIN: Point = Point
    x: 0
    y: 0

main = !->
    %println ORIGIN.x, ", ", ORIGIN.y
```

## Keeping Fields Private

Whenever you want to hide internal fields so callers must go through a constructor or methods (just like `std`'s `Vec` and `HashMap` do), simply omit `<` on those fields. We'll see how `impl` blocks work in [Section 5.3](ch05-03-method-syntax.md), and how `<` controls module-level visibility in [Chapter 7](ch07-00-packages-and-modules.md).
