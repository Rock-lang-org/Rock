# Shared-State Concurrency

When multiple threads need to read and **update** the same piece of data, Rock pairs two smart pointers:

- **`Mutex T`** (*mutual exclusion*) ensures only one thread can access the inner `T` at a time.
- **`Arc T`** (from [Chapter 13](ch13-00-smart-pointers.md)) lets multiple threads share ownership of that `Mutex`.

## Sharing a Counter with `Arc (Mutex I64)`

To access the data inside a `Mutex`, call `.lock!`, which blocks until the lock is acquired and returns a `MutexGuard T`. While you hold the guard, you can read or mutate the protected value via `.get!` / `.get_mut!` (or `*guard`). The moment the guard goes out of scope, its `Drop` implementation unlocks the mutex automatically — you can never forget to unlock!

```rock
> std::concurrency::thread::spawn

increment_shared: Arc (Mutex I64) -> I64
increment_shared = shared ->
    mut guard = (*shared).lock!
    value = guard.get_mut!
    *value = *value + 1
    *value

main = !->
    counter = Arc::new (Mutex::new 0)
    mut handles = Vec::new!

    mut i = 0
    while i < 4
        shared = counter.clone!
        worker = -> increment_shared shared
        handles_ref = &mut handles
        spawn worker
            <&> (handle !-> handles_ref.push handle)
            <!> (err !-> %println "spawn failed: ", err)
        i = i + 1

    for handle in handles
        handle.join!
            <!> (err !-> %println "join failed: ", err)

    final_guard = (*counter).lock!
    %println "final count = ", *(final_guard.get!)
```

Look how cleanly ownership, RAII, and functional error handling work together here:

1. Each iteration clones the `Arc` into `shared` and binds a named `worker` that calls `increment_shared shared`.
2. `spawn worker <&> (...) <!> (...)` pushes the `JoinHandle` on success or logs any `ThreadError` without nested `match` blocks.
3. Inside `increment_shared`, `guard` is dropped as soon as the function returns, releasing the lock immediately.
4. After joining all four workers, `main` locks the mutex one last time and prints `final count = 4`.

## Non-Blocking Locks with `try_lock!`

If you don't want a thread to wait when a mutex is already held by another thread, use `.try_lock!`, which returns `Option (MutexGuard T)`:

- `Some guard` if the lock was immediately acquired.
- `None` if another thread currently holds the lock.

Keep critical sections (the scope in which a `MutexGuard` lives) as short as possible so other threads aren't kept waiting unnecessarily.
