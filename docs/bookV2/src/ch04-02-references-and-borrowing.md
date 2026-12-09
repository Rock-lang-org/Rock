# References and Borrowing

Instead of moving ownership into a function and moving it back out, we can pass a **reference** to the value. A reference is like a pointer that is guaranteed by the compiler to point to a valid value for as long as you use it — without ever owning that value. Creating a reference is called **borrowing**.

## Shared References (`&T`)

Here is a function that measures a `String` by borrowing it with `&String`:

```rock
calculate_length: &String -> I64
calculate_length = text ->
    text.len!

main = !->
    s1 = String::from "hello"
    len = calculate_length &s1
    %println "The length of '", s1, "' is ", len
```

Look closely at two details:

1. In the call `calculate_length &s1`, the `&` operator creates a **shared reference** to `s1`. Ownership stays with `s1`.
2. In the signature `calculate_length: &String -> I64`, `&String` tells both the compiler and any caller that `calculate_length` only borrows the string and will never consume or drop it.

Because `calculate_length` does not own `s1`, nothing is dropped when `text` goes out of scope, and `s1` is still completely usable in `main` afterward.

By default, references are **immutable** (shared): you can read through a `&T`, and you can have as many shared references to the same value as you like at the same time, because reading never causes conflicts.

## Mutable References (`&mut T`)

If you want a function to modify a borrowed value, pass a **mutable reference** `&mut T`:

```rock
append_world: &mut String -> ()
append_world = text !->
    text.push_str ", world!"

main = !->
    mut s = String::from "hello"
    append_world &mut s
    s.println!
```

Three things line up here:

1. `s` is declared with `mut` so it permits mutable borrowing.
2. We create a mutable reference with `&mut s`.
3. `append_world` accepts `&mut String`, signaling clearly in its signature that it will mutate the caller's string.

### Dereferencing (`*`)

For scalar values like `I64`, you can read or write the underlying value through a reference using the dereference operator `*`:

```rock
add_ten: &mut I64 -> ()
add_ten = target !->
    *target = *target + 10

main = !->
    mut score = 32
    add_ten &mut score
    score.println!
```

`*target` follows the reference to `score` itself, changing `score` from `32` to `42`.

## The Borrowing Rules

Mutable references come with one crucial restriction: **while a mutable reference to a value is active, no other references (shared or mutable) to that value may be used.**

```rock
// Valid: `r1` and `r2` are both shared references
main = !->
    s = String::from "hello"
    r1 = &s
    r2 = &s
    %println r1, " and ", r2
```

Trying to use a shared reference and a mutable reference at the same time is a compile-time error:

<!-- compile-fail: borrow -->
```rock
main = !->
    mut s = String::from "hello"
    r1 = &s
    r2 = &mut s
    %println r1, " ", r2
```

This rule prevents *data races* and *aliasing bugs* at compile time — situations where one piece of code is reading data while another piece of code is changing or reallocating it out from under the reader.

### When a Borrow Ends

A reference's scope starts where it is introduced and continues only through the **last time it is used** — not necessarily until the end of the enclosing block. That means this compiles cleanly:

```rock
main = !->
    mut s = String::from "hello"
    r1 = &s
    r2 = &s
    %println r1, " and ", r2
    // `r1` and `r2` are never used after this line

    r3 = &mut s
    r3.push_str "!"
    r3.println!
```

Because `r1` and `r2` are finished before `r3` is created, the borrows do not overlap.

### Reborrowing

When you already hold a `&mut T` and want to pass it to another function without permanently moving the reference itself, Rock can *reborrow* it temporarily:

```rock
bump: &mut I64 -> ()
bump = n !->
    *n = *n + 1

bump_twice: &mut I64 -> ()
bump_twice = n !->
    bump &mut *n
    bump &mut *n

main = !->
    mut count = 0
    bump_twice &mut count
    count.println!
```

Rock also supports the compact shorthand `&^*n` for `&mut *n`.

## Preventing Dangling References

In languages with raw pointers, it's easy to accidentally create a *dangling pointer* — a reference to memory that has already been freed. Rock's compiler guarantees that references can never dangle: if you try to return a reference to a local value that is about to be dropped, the compiler rejects it. Instead, return the owned value directly so ownership moves out to the caller.

## Recap of References

At any given point in your code, you can have **either**:

- Any number of shared references (`&T`), **or**
- Exactly one mutable reference (`&mut T`).

And references must always point to valid data. Next, let's look at a special kind of reference that borrows just a *portion* of a string or array: the **slice**.
