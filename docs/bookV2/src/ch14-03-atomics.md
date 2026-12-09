# Atomics

For simple shared counters or flags, locking a `Mutex` can be heavier than necessary. Rock's standard library provides `AtomicU64` (`std::concurrency::atomic::AtomicU64`), which performs sequentially consistent atomic hardware operations without a mutex lock.

```rock
> std::concurrency::atomic::AtomicU64
> std::concurrency::thread::spawn

main = !->
    hits = Arc::new (AtomicU64::new 0)
    worker_hits = hits.clone!

    match spawn (->
        (*worker_hits).fetch_add 1
        (*worker_hits).fetch_add 1
        return)
        Ok handle =>
            match handle.join!
                Ok _ =>
                    total = (*hits).fetch_add 0
                    %println "total hits = ", total
                Err err => %println "join failed: ", err
        Err err => %println "spawn failed: ", err
```

`AtomicU64` supports `.fetch_add`, `.fetch_sub`, `.exchange`, and `.store`, all taking a shared receiver (`@`), so multiple threads can safely update an `Arc AtomicU64` concurrently without needing `Mutex`.

## Summary

You now know how to write safe, concurrent Rock programs using `spawn` / `join!`, `Arc (Mutex T)`, `try_lock!`, and `AtomicU64` — with the compiler verifying `Owned` and `Send` contracts before your code ever runs.

Next, in **Chapter 15**, we'll explore one of Rock's most distinctive superpowers beyond Rust: **Higher-Kinded Types and `do` Notation**!
