# Rock standard library

`rock.toml` declares `src/lib.rk` as the library entry point. All Rock sources
live under `src/`; each domain directory has a `mod.rk` that declares its
children and re-exports its public API.

| Module | Responsibility |
| --- | --- |
| `mem` | Allocation, owned heap values, destruction, sizes, and memory helpers |
| `cmp` | Equality and ordering |
| `num` | Arithmetic traits and numeric helpers |
| `ops` | Bitwise, unary, and compound assignment operators, dereferencing, indexing, and ranges |
| `functional` | Callables, composition, mapping, binding, folding, and traversal |
| `collections` | Vectors, hash maps, borrowed slices, and eager traversal |
| `string` | Owned strings and borrowed UTF-8 operations |
| `control` | Option, Result, and short-circuiting protocols |
| `io` | Shared I/O contracts, files, and networking |
| `concurrency` | Shared ownership, mutexes, thread-safety markers, and threads |
| `ffi` | C library declarations |

`clone`, `convert`, `show`, `hash`, `fmt`, and `env` remain standalone modules.

## Development additions

The [v0.7.1 release notes](../docs/release-notes/v0.7.1.md) track changes since
v0.7.0; rebuild std with the same compiler as its consumers.

- `fmt` exports `%format` and `%println` through the prelude. They concatenate
  `Show` representations of comma-separated values, without format strings.
- The prelude imports `Some`, `None`, `Ok`, and `Err` as short constructors;
  qualified `Option::Some` and `Result::Ok` remain valid.
- Fixed arrays convert into `Vec` with `Vec::from` or `.into!` across lengths.
  `Vec U8` provides `extend_from_slice` for bulk byte append.
- `std::io::fs::read_to_string` returns `Result String, IoError`, reads through
  EOF, retries interrupted reads, and validates UTF-8 without discarding NULs.

```rock
main = !->
    values: Vec I64 = Vec::from [1, 2, 3]
    message = %format "items: ", values.len!
    %println message
```

This prints `items: 3`. See the book's [prelude](https://rock-lang-org.github.io/Rock/book/appendix-04-prelude.html)
and [file I/O](https://rock-lang-org.github.io/Rock/book/ch11-00-io-project.html) chapters for the contracts.

## Integer arithmetic and comparisons

Integer types provide `checked_*`, `wrapping_*`, `saturating_*`, and
`overflowing_*` methods through `Integer`. Checked methods return `Option`;
overflowing methods return a wrapped value and an overflow flag. Explicit
methods do not depend on the build profile.

```rock
main = !->
    largest = 255 as U8
    (largest.wrapping_add (1 as U8)).println!
    (largest.saturating_add (1 as U8)).println!
    match largest.checked_add (1 as U8)
        Option::Some value => value.println!
        Option::None => "overflow".println!
```

This prints `0`, `255`, and `overflow`. Ordinary integer addition, subtraction,
multiplication, negation, and shifts check overflow in development builds and
wrap in release builds; division by zero and signed minimum divided or
remaindered by `-1` always fail. The policy is the program's own: std's
operators read `~OverflowChecks!`, and each program compiles them with its
build's setting, so the same prebuilt std serves debug and release builds.

`PartialEq {Rhs = Self}` provides equality with a default right-hand operand type;
same-type bounds use `T: PartialEq`, while cross-type bounds use `T: PartialEq U`. `String` and `&Str` support equality in
both directions. `PartialOrd` provides ordinary ordering comparisons. `Eq`
requires `PartialEq Self` and promises reflexive equality; `Ord` promises a
total ordering. Floats implement
only the partial traits: comparisons with NaN are unordered, `NaN == NaN` is
false, and `NaN != NaN` is true.
Operator precedence declarations stay in `src/lib.rk`. The prelude stays in
`src/prelude.rk`, preserving the existing automatically imported vocabulary.

Public facades keep application imports short:

```rock
> std::collections::Vec
> std::control::Option
> std::mem::Box
> std::string::String

main = !->
    mut values: Vec I64 = Vec::new!
    values.push 42
    first: Option I64 = Option::Some values[0]
    first.println!
    boxed = Box::new 42
    (*boxed).println!
    text = String::from "hello"
    text.println!
```

Files and networking remain explicit submodules: `std::io::fs::File` and
`std::io::net::TcpStream`. Threads are available through
`std::concurrency::thread`. Unsafe raw storage remains available through
`std::mem::raw_buffer`, but is not re-exported by the memory facade or prelude.
The atomic implementation module remains private.

The former flat module paths are not retained as aliases. Rebuild std
artifacts alongside the compiler and update explicit imports to the new paths.
