# Reference-Counted Sharing with `Arc T`

In [Chapter 4](ch04-00-understanding-ownership.md), we learned that every value has a single owner. Most of the time, single ownership plus borrowing is all you need. Occasionally, however, a single piece of data genuinely needs **multiple owners** — for instance, shared configuration or state accessed by several worker threads, where no single thread knows which one will finish last.

For shared ownership, Rock provides `Arc T` (**Atomic Reference Counted**, in the prelude):

```rock
main = !->
    shared = Arc::new (String::from "configuration")
    reader_a = shared.clone!
    reader_b = shared.clone!

    %println "a: ", *reader_a
    %println "b: ", *reader_b
```

When you call `shared.clone!`, `Arc` does **not** copy the underlying `String`. Instead, it atomically increments a reference counter and hands back a new `Arc` pointing to the exact same heap allocation. As each `Arc` goes out of scope, its `Drop` implementation decrements the counter; when the last `Arc` is dropped and the count reaches `0`, the inner `String` is freed automatically.

`Arc T` provides **shared, immutable** access to `T` (via `Deref`). To share *mutable* data safely across multiple threads, combine `Arc` with `Mutex` — which brings us straight into **[Chapter 14](ch14-00-concurrency.md): Fearless Concurrency**!
