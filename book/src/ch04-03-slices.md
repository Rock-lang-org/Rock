# The Slice Type

*Slices* let you borrow a contiguous sequence of elements inside a string or array rather than the whole thing. Like any reference, a slice does not own the underlying data.

## String Slices (`&Str`)

A *string slice* is a reference to part (or all) of a `String`, written with the type `&Str`. Create one with a range inside square brackets:

```rock
main = ->
    s = String::from "hello world"
    hello = &s[0..5]
    world = &s[6..11]
    %println hello, " / ", world
```

The range `0..5` starts at byte index `0` and goes up to (but not including) byte index `5`. You can omit the start when slicing from `0`, omit the end when slicing to the end, or omit both to borrow the entire string as a `&Str`:

```rock
main = ->
    s = String::from "hello world"
    first = &s[..5]
    rest = &s[6..]
    whole = &s[..]
    %println first, " | ", rest, " | ", whole
```

> **Note on UTF-8:** String lengths and slice indices in Rock count **bytes**, and slicing checks that both boundaries fall on valid UTF-8 character boundaries. We'll explore UTF-8 text and Unicode scalars (`Char`) in detail in [Chapter 8](ch08-00-collections.md).

### String Literals Are Slices

Remember string literals like `"Hello, Rock!"` from [Chapter 1](ch01-00-getting-started.md)? Now you know their exact type:

```rock
main = ->
    greeting: &Str = "Hello, Rock!"
    greeting.println!
```

A string literal has type `&Str`: it is an immutable slice pointing directly to the text stored in your compiled binary.

### Prefer `&Str` Over `&String` in Parameters

If you write a function that only needs to read text, accepting `&Str` is strictly more flexible than accepting `&String`:

```rock
first_word: &Str -> &Str
first_word = text ->
    match text.find " "
        Some space_idx => &text[..space_idx]
        None => text

main = ->
    owned = String::from "hello world"
    literal = "rock language"

    %println (first_word &owned[..])
    %println (first_word literal)
```

Because `first_word` takes `&Str`, it works seamlessly on a slice of an owned `String` *and* on a string literal — and because the returned slice borrows from `owned`, the compiler guarantees that `owned` cannot be mutated or dropped while that slice is still in use!

## Array Slices (`&[T]` and `&mut [T]`)

Just as `&Str` borrows part of a string, `&[T]` borrows a contiguous view of any fixed-size array `[T; N]` (or later, a `Vec T`):

```rock
sum_slice: &[I64] -> I64
sum_slice = values ->
    total = 0
    for n in *values
        total = total + n
    total

main = ->
    a = [10, 20, 30, 40, 50]
    middle: &[I64] = &a[1..4]
    %println "middle sum = ", sum_slice middle
    %println "full sum = ", sum_slice &a[..]
```

Notice how powerful this is: `sum_slice` doesn't care whether the original array had 3 elements, 5 elements, or 500 elements — it works on any `&[I64]` slice.

You can also create a mutable slice `&mut [T]` from a `mut` array when a function needs to modify elements in place (just like `stream.read (&mut buffer)` does in the web server of [Chapter 18](ch18-01-single-threaded.md)):

```rock
zero_out: &mut [I64] -> ()
zero_out = values ->
    i = 0
    while i < values.len!
        values[i] = 0
        i = i + 1

main = ->
    mut nums = [1, 2, 3, 4]
    zero_out &mut nums[1..3]
    %println nums[0], " ", nums[1], " ", nums[2], " ", nums[3]
```

This prints `1 0 0 4`: only the sliced middle elements were modified.

## Summary

The concepts of ownership, borrowing, and slices give Rock compile-time memory safety with zero runtime overhead. Every value has a clear owner, references let you share or mutate data without losing track of who cleans it up, and slices let you work with parts of strings and arrays safely.

Now that you understand ownership, we are ready to build our own custom data types — starting with **structs** in [Chapter 5](ch05-00-structs.md)!
