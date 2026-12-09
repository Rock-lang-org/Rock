# Unsafe Rock and Raw Pointers

Rock's borrow checker is conservative by design: it guarantees memory safety at compile time, which occasionally means rejecting low-level patterns (like implementing `Vec` or `HashMap`, or talking to C libraries) that the compiler cannot prove safe on its own.

For those boundaries, Rock provides **`unsafe`**. Marking a block or function `unsafe` does **not** disable the borrow checker — it unlocks a small set of low-level operations where *you* are responsible for upholding memory safety:

- Dereferencing a raw pointer (`*T`)
- Calling an `unsafe` function or foreign C (`extern`) function
- Performing raw pointer arithmetic or low-level casts

## Raw Pointers (`*T`)

Unlike `&T` and `&mut T`, a raw pointer `*T` can be null, can alias arbitrarily, and is not tracked for lifetimes. Creating a raw pointer from a reference is safe; **dereferencing** it requires `unsafe`:

```rock
main = !->
    mut value = 10
    ptr: *I64 = &mut value as *I64

    unsafe
        *ptr = 42
        %println "through raw pointer: ", *ptr
```

## Unsafe Functions and Safe Abstractions

Mark a function `unsafe` when callers must uphold invariants the compiler cannot check (such as passing a non-null, properly aligned pointer). The best practice in Rock — just like in `std::collections::Vec` and `std::io::fs::File` — is to keep `unsafe` blocks tiny and wrap them inside a **safe public API** whose types and `Drop` implementation enforce the invariants for every caller:

```rock
unsafe read_offset: *I64 -> I64 -> I64
unsafe read_offset = base, index ->
    unsafe base[index]

// Safe wrapper: bounds-checks before entering `unsafe`
safe_get: &[I64] -> I64 -> Option I64
safe_get = slice, index ->
    if index < 0 || index >= slice.len!
        None
    else
        Some (unsafe read_offset slice.as_ptr!, index)

main = !->
    data = [10, 20, 30]
    %println safe_get &data[..], 1
    %println safe_get &data[..], 9
```

Never use `unsafe` to work around a borrow-checker error in ordinary application code — always keep `unsafe` isolated behind clear, auditable boundaries.
