# Running Code on Cleanup with `Drop`

The second core trait for smart pointers is `Drop`, which lets you customize what happens when a value goes out of scope. Files close their OS descriptors, mutex guards unlock their mutexes, and `Box`, `String`, and `Vec` free their heap buffers — all through `Drop`.

## Implementing `Drop`

Implement `Drop` by defining its single consuming method `~@drop`:

```rock
struct CustomResource
    label: &Str

impl CustomResource
    new: &Str -> CustomResource
    new = label -> CustomResource
        label: label

impl Drop for CustomResource
    ~@drop = ->
        %println "Dropping resource: ", self.label
        return

main = !->
    first = CustomResource::new "first"
    second = CustomResource::new "second"
    "Resources created.".println!
```

Running this prints:

```text
Resources created.
Dropping resource: second
Dropping resource: first
```

Notice two important guarantees:

1. **Deterministic cleanup**: `~@drop` runs automatically the moment a value leaves scope — never late, never skipped, and never twice. Even discarded expressions (such as the value of an `if` branch without `else` or a `while` body) are dropped promptly.
2. **Reverse order (LIFO)**: Variables are dropped in the reverse order they were created (`second` before `first`), so later values that may depend on earlier ones are always cleaned up first.

## `Copy` and `Drop` Are Mutually Exclusive

A type cannot implement both `Copy` and `Drop`: if a type requires custom cleanup logic (like freeing heap memory or closing a file), silently duplicating its bytes on assignment would cause a double-cleanup bug.
