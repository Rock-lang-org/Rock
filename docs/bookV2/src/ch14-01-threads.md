# Using Threads to Run Code Simultaneously

Most operating systems run each program in a *process*, and within a process you can split work across multiple independent **threads** that execute simultaneously on different CPU cores.

## Spawning and Joining a Thread

Import `spawn` from `std::concurrency::thread`. `spawn` takes a zero-argument closure (`FnOnce (), T`), launches an OS thread to run it, and returns `Result (JoinHandle T), ThreadError`. Calling `.join!` on the `JoinHandle` waits for the thread to finish and hands back its return value:

```rock
> std::concurrency::thread::spawn

main = !->
    match spawn (-> 21 * 2)
        Ok handle =>
            match handle.join!
                Ok value => %println "worker returned: ", value
                Err err => %println "join failed: ", err
        Err err => %println "spawn failed: ", err
```

Notice that thread creation and joining are both explicit `Result` values — no silent failures or exceptions. If you drop a `JoinHandle` without calling `.join!`, the thread is detached automatically.

## Detached Background Tasks

When you want to launch a background task and don't need to wait for a return value, use `spawn_detached` (which takes a `FnOnce (), ()` closure and returns `Result (), ThreadError`):

```rock
> std::concurrency::thread::spawn_detached

main = !->
    match spawn_detached (->
        "background work".println!
        return)
        Ok _ => "launched background task".println!
        Err err => %println "spawn failed: ", err
```

Keep in mind that exiting `main` ends the whole process without waiting for detached threads. Whenever work *must* complete before the program exits, use `spawn` and `.join!`.

## Owned Captures and `Send`

Because a spawned thread can outlive the function that created it, the compiler enforces two safety contracts on the closure you pass to `spawn`:

1. **`Owned`**: the closure cannot borrow references to local stack variables that might be dropped while the thread is still running.
2. **`Send`**: the captured data and the thread's return value must be safe to move across thread boundaries.

Passing owned values (like `String`, `Vec`, `Arc`, or a struct moved via a consuming `~@` method) satisfies both contracts cleanly:

```rock
> std::concurrency::thread::spawn

main = !->
    message = String::from "hello from worker"
    match spawn (-> message)
        Ok handle =>
            match handle.join!
                Ok text => text.println!
                Err err => %println "join failed: ", err
        Err err => %println "spawn failed: ", err
```

Here `message` moves into the worker thread and then moves back to `main` via `handle.join!`.
