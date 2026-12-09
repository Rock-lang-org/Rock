# Foreign Function Interface (FFI)

Because Rock compiles natively via LLVM and links with the system C linker, calling functions written in C (or any language exposing a C ABI) is direct and zero-overhead.

## Declaring and Calling a Foreign Function

Use `extern` to declare a C function's signature. Calling any foreign function requires `unsafe`, because Rock cannot verify the C code's memory safety:

```rock
extern abs: I32 -> I32

main = !->
    result = unsafe abs (-42 as I32)
    %println "abs(-42) = ", result
```

## Custom Foreign Link Names (`extern "symbol"`)

Sometimes a C symbol's name clashes with a Rock name or doesn't follow your naming style. Put the C symbol name in quotes after `extern` to bind it under any Rock name you choose:

```rock
extern "abs" c_abs: I32 -> I32

main = !->
    result = unsafe c_abs (-7 as I32)
    %println "c_abs(-7) = ", result
```

Note that if two `extern` declarations refer to the same foreign symbol, they must agree on its signature — conflicting signatures are a compile-time error.

## C Strings and Owning Foreign Allocations

C APIs expect NUL-terminated byte pointers (`*U8`). Rock's `String` stores a trailing NUL byte so `.as_ptr!` can be passed safely to read-only C string functions like `strlen`:

```rock
extern strlen: *U8 -> U64

main = !->
    text = String::from "Rock FFI"
    len = unsafe strlen text.as_ptr!
    %println "C strlen = ", len
```

When a C library allocates memory that you must later `free` (or close with a C destructor), wrap the raw pointer in a small Rock struct and call the C release function inside `impl Drop` — turning a manual C lifecycle into automatic, leak-free RAII!

## Summary

Custom operators, declarative `%` macros, `unsafe` blocks, and `extern` FFI give you full systems-level reach whenever you need it, without complicating everyday safe Rock code.

Now, for our **Final Project ([Chapter 18](ch18-00-final-project.md))**, let's bring everything together and build a **multithreaded HTTP web server** from scratch!
