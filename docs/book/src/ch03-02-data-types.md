# Data Types

Every value in Rock has a specific *data type*, which tells the compiler what kind of data it is and what operations are allowed on it. Because Rock is *statically typed*, the compiler must know the types of all values at compile time. Usually it can infer them automatically; when a type could be ambiguous, you add a type annotation.

Let's look at two broad categories of built-in types: **scalar** types and **compound** types.

## Scalar Types

A *scalar* type represents a single value. Rock has four primary scalar families: integers, floating-point numbers, booleans, and characters.

### Integer Types

An *integer* is a number without a fractional component. Rock provides signed (`I`) and unsigned (`U`) integers in four bit widths:

| Length | Signed | Unsigned |
| --- | --- | --- |
| 8-bit | `I8` | `U8` |
| 16-bit | `I16` | `U16` |
| 32-bit | `I32` | `U32` |
| 64-bit | `I64` | `U64` |

- Signed types store numbers from `-(2^(n-1))` to `2^(n-1) - 1`, where `n` is the number of bits (for example, `I8` holds `-128` through `127`).
- Unsigned types store numbers from `0` to `2^n - 1` (for example, `U8` holds `0` through `255`, and `U64` supports the full range up to `18446744073709551615`).

When you write an integer literal without a type annotation, Rock defaults to `I64` — a great default for everyday arithmetic.

```rock
main = ->
    default_int = 42
    byte: U8 = 255
    offset: I32 = -12
    large: U64 = 18446744073709551615
    %println default_int, " ", byte, " ", offset, " ", large
```

#### Integer Overflow

What happens if you try to store a number outside a type's range — say, adding `1` to a `U8` holding `255`?

- In **debug** builds (`rock build` / `rock run`), Rock checks for integer overflow and traps (terminates the program) so bugs surface immediately.
- In **release** builds (`rock build --release`), overflow wraps around using two's complement arithmetic (`255 + 1` becomes `0`) for maximum speed.

Never rely on wrapping overflow for correctness unless you explicitly intend it.

### Floating-Point Types

Rock has two primitive types for numbers with decimal points: `F32` (32-bit) and `F64` (64-bit). The default is `F64`, which offers roughly double the precision at comparable speed on modern CPUs:

```rock
main = ->
    x = 2.0
    y: F32 = 3.5
    %println x, " ", y
```

### Numeric Operations and Casts

Rock supports the standard arithmetic operators on numbers of the same type: `+`, `-`, `*`, `/`, and `%` (remainder). Integer division truncates toward zero.

```rock
main = ->
    sum = 5 + 10
    difference = 95.5 - 4.3
    product = 4 * 30
    quotient = 56.7 / 32.2
    truncated = 7 / 2
    remainder = 43 % 5
    %println sum, " ", difference, " ", product, " ", quotient, " ", truncated, " ", remainder
```

Rock does **not** implicitly convert between numeric types — adding an `I64` and an `F64` is a type error. Use `as` to convert explicitly:

```rock
main = ->
    whole: I64 = 7
    precise: F64 = (whole as F64) / 2.0
    %println precise
```

### The Boolean Type

`Bool` has two possible values: `true` and `false`. Booleans are primarily used in conditions such as `if` expressions:

```rock
main = ->
    t = true
    f: Bool = false
    %println t, " ", f
```

### The Character Type

`Char` represents a single **Unicode scalar value**, written in single quotes (as opposed to double quotes for strings):

```rock
main = ->
    letter = 'z'
    greek: Char = 'λ'
    spark = '★'
    %println letter, " ", greek, " ", spark
```

A `Char` can hold accented letters, emoji, CJK characters, and mathematical symbols — not just ASCII.

## Compound Types

*Compound* types group multiple values into one type. Rock has two primitive compound types: **tuples** and **arrays**.

### The Tuple Type

A *tuple* groups together a fixed number of values that can have **different** types. Write a tuple as a comma-separated list inside parentheses:

```rock
main = ->
    tup: (I64, F64, Bool) = (500, 6.4, true)
    (x, y, z) = tup
    %println "y is ", y
    %println "first element is ", tup.0
```

You can access tuple elements in two ways:

1. **Destructuring**: `(x, y, z) = tup` unpacks the tuple into three separate bindings.
2. **Dot indexing**: `tup.0` gets the first element, `tup.1` the second, and so on (indices start at `0`). Nested tuples can be indexed directly without extra parentheses, such as `nested.1.0`:

```rock
main = ->
    nested = (1, (20, 30))
    %println nested.1.0
```

The empty tuple `()` is called **unit**. It has only one value — also written `()` — and represents "no meaningful value." Functions that don't return a specific result implicitly return `()`.

### The Array Type

An *array* holds a fixed number of values that must all have the **same** type. Write an array as a comma-separated list inside square brackets:

```rock
main = ->
    numbers = [10, 20, 30, 40, 50]
    first = numbers[0]
    second = numbers[1]
    %println first, " ", second
```

An array's type is written `[T; N]`, where `T` is the element type and `N` is its compile-time length. You can also initialize every element to the same value with `[value; N]`, and you can use a `const` as the length:

```rock
const BOARD_SIZE: U64 = 4

main = ->
    zeros: [I64; BOARD_SIZE] = [0; BOARD_SIZE]
    grid = [[1, 2], [3, 4]]
    %println zeros[0], " ", grid[1][0]
```

Arrays are ideal when you know the exact number of elements at compile time (like the 12 months of the year or a fixed-size byte buffer). When you need a list that can grow or shrink at runtime, you'll use `Vec T`, which we'll cover in [Chapter 8](ch08-00-collections.md).
