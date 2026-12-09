# Generic Data Types and Functions

Generics let you write one definition that works across many concrete types instead of duplicating the same logic for `I64`, `F64`, and `String`.

## Generic Structs and Enums

Put type parameters after the type name, separated by commas:

```rock
struct Pair A, B
    first: A
    second: B

impl Pair A, B
    new: A -> B -> Pair A, B
    new = first, second -> Pair
        first: first
        second: second

    @first_ref: &A
    @first_ref = -> &self.first

    @second_ref: &B
    @second_ref = -> &self.second

main = !->
    p = Pair::new 42, "answer"
    %println p.first_ref!, " -> ", *p.second_ref!
```

Notice that `main` doesn't need a type annotation on `p` — Rock infers `Pair I64, &Str` automatically from the arguments passed to `Pair::new`. When you *do* write a generic type explicitly (in a signature or annotation), Rock uses **spaces and commas**, not angle brackets: `Pair I64, &Str`, `Vec I64`, `Result String, IoError`.

### Default Type Arguments

You can give trailing type parameters a default inside curly braces `{B = A}`. Callers who write an explicit type annotation (such as in a struct field or function signature) can omit the second argument when both halves share a type:

```rock
struct Pair A, {B = A}
    first: A
    second: B

impl Pair A, B
    new: A -> B -> Pair A, B
    new = first, second -> Pair
        first: first
        second: second

    @first: &A
    @first = -> &self.first

    @second: &B
    @second = -> &self.second

sum_same: Pair I64 -> I64
sum_same = pair -> *(pair.first!) + *(pair.second!)

main = !->
    same = Pair::new 1, 2
    mixed = Pair::new 1, true
    %println (sum_same same), " ", mixed.second!
```

### Type Aliases

Use `type` to give a shorter name to a complex or frequently repeated type:

```rock
type GridRow = [I64; 3]
type IntResult E = Result I64, E

main = !->
    row: GridRow = [1, 2, 3]
    ok: IntResult &Str = Ok row[0]
    %println ok
```

A type alias does not create a brand-new type; it is a transparent synonym for the underlying type.

## Generic Functions

In function and method signatures (and `impl` headers), single uppercase letters like `T`, `A`, or `B` automatically introduce generic type parameters:

```rock
identity: T -> T
identity = value -> value

first_of: (A, B) -> A
first_of = pair -> pair.0

main = !->
    %println identity 42
    %println identity "rock"
    %println first_of (10, true)
```

> **Scope rule:** Single-letter implicit generics apply in function/method signatures and `impl` headers. Inside struct and enum fields, type aliases, trait bounds, and function bodies, declare the type parameter explicitly on the enclosing item.

### Signatureless Generic Functions

When you omit a function's signature, Rock infers a generic interface automatically if the function works across multiple call sites:

```rock
print_twice = value !->
    value.println!
    value.println!

main = !->
    print_twice 7
    print_twice "hello"
```

Write an explicit signature whenever a function is part of a public API or you want to pin down its exact contract.

## Const Array-Length Parameters (`N: usize`)

Generics aren't limited to types — you can also parameterize over **fixed array lengths** with `N: usize` (and give them defaults with `{N: usize = 4}`):

```rock
struct Buffer T, {N: usize = 4}
    data: [T; N]

impl Buffer T, N
    new: [T; N] -> Buffer T, N
    new = data -> Buffer
        data: data

    @at: I64 -> &T
    @at = idx -> &self.data[idx]

filled: [I64; N] -> [I64; N]
filled = _ -> [7; N]

main = !->
    buf = Buffer::new (filled [1, 2])
    default_buf = Buffer::new ([0; 4])
    %println (buf.at 1), " ", (default_buf.at 0)
```

## Zero-Cost Performance

Rock compiles generics using **monomorphization**: at compile time, the compiler generates specialized machine code for each concrete type you actually use (`identity` for `I64`, `identity` for `&Str`, etc.). That means generic code runs just as fast as hand-written concrete code.
