# What Is Ownership?

Every program has to manage the memory it uses while running. Some languages use a garbage collector that periodically scans for unused memory; others require the programmer to explicitly allocate and free memory by hand. Rock takes a third approach: memory is managed through a system of **ownership** with a set of rules checked by the compiler. If any rule is violated, the program won't compile. None of the ownership rules slow your program down at runtime.

## The Ownership Rules

Keep these three rules in mind as we work through the examples:

1. Each value in Rock has an *owner*.
2. There can only be **one** owner at a time.
3. When the owner goes out of scope, the value is automatically *dropped* (its memory is freed).

## Variable Scope

A *scope* is the range within a program for which a binding is valid. Look at this simple binding:

```rock
main = !->
    // `greeting` is not valid here; it hasn't been declared yet
    greeting = "hello" // `greeting` is valid from this point forward
    greeting.println!
// this scope is now over, so `greeting` is no longer valid
```

For simple fixed-size values like `I64`, `Bool`, or string literals, memory is trivial: the compiler knows their size at compile time. To see ownership in action, we need a type whose data lives on the **heap** — memory requested at runtime because its size can grow or change.

## The `String` Type

So far we've seen string literals like `"hello"`, which are hardcoded directly into your program and cannot grow. For text that is built or modified at runtime, Rock provides the `String` type:

```rock
main = !->
    mut s = String::from "hello"
    s.push_str ", world!"
    s.println!
```

`String::from "hello"` allocates a buffer on the heap and copies `"hello"` into it. Calling `s.push_str ", world!"` appends more text to that heap buffer (which is why `s` is marked `mut`).

When `s` goes out of scope at the end of `main`, Rock automatically frees the heap buffer for you. You never have to remember to call `free`, and you can't accidentally free it twice.

## Moves: Transferring Ownership

Now look at what happens when we assign one `String` to another:

```rock
main = !->
    s1 = String::from "hello"
    s2 = s1
    s2.println!
```

This looks just like `x = 5` followed by `y = x`, but something very different happens under the hood.

A `String` is made of two parts: a small **header on the stack** (a pointer `ptr` to the heap buffer, the current byte `len`, and the allocated `capacity`) and the **UTF-8 bytes on the heap**:

```text
   s1 (stack)                     heap buffer
┌──────────┬───────┐         ┌───────┬───────┐
│ ptr      │ ──────┼────────>│ index │ value │
│ len      │   5   │         ├───────┼───────┤
│ capacity │   5   │         │   0   │  'h'  │
└──────────┴───────┘         │   1   │  'e'  │
                             │   2   │  'l'  │
                             │   3   │  'l'  │
                             │   4   │  'o'  │
                             └───────┴───────┘
```

When we write `s2 = s1`, Rock copies only the three stack fields — **not** the heap buffer. If Rock left *both* `s1` and `s2` valid, then when both went out of scope, Rock would try to free the same heap memory **twice** — a serious memory bug known as a *double free*.

Instead, Rock **moves** ownership from `s1` to `s2` and immediately invalidates `s1`:

```text
   s1 (invalidated)               heap buffer
┌──────────┬───────┐         ┌───────┬───────┐
│ ptr      │   ✗   │   ┌────>│   0   │  'h'  │
│ len      │   ✗   │   │     │   1   │  'e'  │
│ capacity │   ✗   │   │     │   2   │  'l'  │
└──────────┴───────┘   │     │   3   │  'l'  │
                       │     │   4   │  'o'  │
   s2 (stack — owner)  │     └───────┴───────┘
┌──────────┬───────┐   │
│ ptr      │ ──────┼───┘
│ len      │   5   │
│ capacity │   5   │
└──────────┴───────┘
```

After `s2 = s1`, `s2` is the sole owner of the string. If you try to use `s1` afterward, the compiler stops you:

<!-- compile-fail: move -->
```rock
main = !->
    s1 = String::from "hello"
    s2 = s1
    %println s1, " ", s2
```

Because `s1` was moved into `s2`, only `s2` will free the memory when it goes out of scope. No double free is possible, and moving is as cheap as copying three words on the stack.

## Explicit Duplication with `clone!`

If you genuinely *do* want two independent heap-allocated copies of a `String`, call `.clone!`:

```rock
main = !->
    s1 = String::from "hello"
    s2 = s1.clone!
    %println "s1 = ", s1, ", s2 = ", s2
```

Here, `s1.clone!` allocates a second heap buffer and copies the bytes into it:

```text
   s1 (stack)                     heap buffer 1
┌──────────┬───────┐         ┌───────────────────┐
│ ptr      │ ──────┼────────>│ 'h','e','l','l','o'│
│ len      │   5   │         └───────────────────┘
│ capacity │   5   │
└──────────┴───────┘
   s2 (stack)                     heap buffer 2
┌──────────┬───────┐         ┌───────────────────┐
│ ptr      │ ──────┼────────>│ 'h','e','l','l','o'│
│ len      │   5   │         └───────────────────┘
│ capacity │   5   │
└──────────┴───────┘
```

Both `s1` and `s2` own their own data, so both remain valid. Writing `.clone!` makes the allocation visible right in your code.

## Stack-Only Data: `Copy`

Wait — why did this work in [Chapter 3](ch03-00-common-programming-concepts.md) without needing `.clone!`?

```rock
main = !->
    x = 5
    y = x
    %println "x = ", x, ", y = ", y
```

Integers like `I64` have a small, fixed size and live entirely on the stack, so copying them is instant and cheap. Types like this implement the `Copy` trait: assigning them creates an independent copy instead of moving, leaving the original binding valid.

The following types are `Copy`:

- All integer types (`I8`–`I64`, `U8`–`U64`) and floating-point types (`F32`, `F64`)
- `Bool` and `Char`
- Arrays `[T; N]` and tuples whose elements are all `Copy`

Once we learn about structs, enums, and traits in Chapters 5 and 10, you can also opt your own simple value types into `Copy` with `impl Copy for MyType` whenever all of their fields are `Copy`.

## Ownership and Functions

Passing a value to a function follows the exact same move-or-copy rules as assignment:

```rock
take_ownership: String -> ()
take_ownership = text !->
    text.println!

make_copy: I64 -> ()
make_copy = number !->
    number.println!

main = !->
    s = String::from "hello"
    take_ownership s
    // `s` has moved into `take_ownership` and is no longer valid here

    x = 5
    make_copy x
    // `I64` is Copy, so `x` is still valid here
    x.println!
```

Returning a value from a function also transfers ownership to the caller:

```rock
give_ownership: () -> String
give_ownership = ->
    String::from "yours"

take_and_give_back: String -> String
take_and_give_back = text ->
    text

main = !->
    s1 = give_ownership!
    s2 = String::from "hello"
    s3 = take_and_give_back s2
    %println s1, " ", s3
```

Having to pass a `String` into a function and return it back every time you just want to *inspect* it would get tedious quickly. What if you want a function to use a value without taking ownership of it? That's what **references** are for — let's look at them next.
