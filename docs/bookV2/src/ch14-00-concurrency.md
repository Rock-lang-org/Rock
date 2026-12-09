# Fearless Concurrency

Handling concurrent programming safely and efficiently is one of the biggest challenges in modern software. In many languages, data races and dangling pointers across threads show up only as rare, mysterious crashes in production.

Rock brings the same compile-time ownership and type system you already know to multithreading:

- A spawned thread closure must **own** its captured data (`Owned`) and that data must be safe to transfer across threads (`Send`).
- Shared mutable state is guarded by `Mutex T` (shared via `Arc (Mutex T)`), and its `MutexGuard` unlocks automatically via `Drop`.
- Simple lock-free counters are supported directly through `AtomicU64`.
