# Atomics and Scheduling Helpers

For simple lock-free counters or low-level synchronization primitives, Rock's standard library provides `AtomicU64` (`std::concurrency::atomic::AtomicU64`), which performs sequentially consistent atomic hardware operations (`exchange`, `fetch_add`, `fetch_sub`, and `store`) on a heap-backed 64-bit unsigned integer:

```rock
> std::concurrency::atomic::AtomicU64

main = !->
    counter = AtomicU64::new (0 as U64)
    exchanged = counter.exchange (3 as U64)
    previous = counter.fetch_add (1 as U64)
    counter.store (5 as U64)
    before_sub = counter.fetch_sub (2 as U64)

    %println "exchanged: ", exchanged, ", previous: ", previous, ", before_sub: ", before_sub
```

This prints `exchanged: 0, previous: 3, before_sub: 5`.

## Scheduling Helpers

`std::concurrency::thread` also exports three scheduling utilities: `current_id!` (the current thread's OS identifier), `yield_now!` (politely hint to the OS scheduler to let another thread run), and `sleep_ms` (pause the current thread for a given number of milliseconds):

```rock
> std::concurrency::thread::current_id
> std::concurrency::thread::yield_now
> std::concurrency::thread::sleep_ms

main = !->
    tid = current_id!
    %println "thread id: ", tid
    yield_now!
    sleep_ms 1
```

## Summary

You now know how to write safe, concurrent Rock programs using `spawn` / `join!`, `Arc (Mutex T)`, `try_lock!`, `AtomicU64`, and thread scheduling helpers — with the compiler verifying `Owned` and `Send` contracts before your code ever runs.

Next, in **[Chapter 15](ch15-00-higher-kinded-types.md)**, we'll explore one of Rock's most distinctive superpowers beyond Rust: **Higher-Kinded Types and `do` Notation**!
