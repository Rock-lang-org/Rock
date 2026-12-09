# Using Threads to Run Code Simultaneously

Most operating systems run each program in a *process*, and within a process you can split work across multiple independent **threads** that execute simultaneously on different CPU cores.

## Spawning and Joining a Thread

Import `spawn` from `std::concurrency::thread`. `spawn` takes a zero-argument callable (`FnOnce (), T`), launches an OS thread to run it, and returns `Result (JoinHandle T), ThreadError`. Calling `.join!` on the `JoinHandle` waits for the thread to finish and hands back its return value (also as a `Result T, ThreadError`).

Declaring the worker as a named function and chaining `spawn`, `.join!`, `<&>`, and `<!>` keeps concurrency completely flat — no nested `match` blocks needed:

```rock
> std::concurrency::thread::spawn

compute_answer = -> 21 * 2
log_error = err !-> %println "thread failed: ", err

main = !->
    spawn compute_answer
        >>- (.join!)
        <&> (value !-> %println "worker returned: ", value)
        <!> log_error
```

Notice how cleanly the pipeline reads: spawn `compute_answer` → join the handle with `>>- (.join!)` → print the value on `Ok` with `<&>` → log any `ThreadError` on `Err` with `<!>`. If you drop a `JoinHandle` without calling `.join!`, the thread is detached automatically.

## Detached Background Tasks

When you want to launch a background task and don't need to wait for a return value, use `spawn_detached` (which takes a `FnOnce (), ()` callable and returns `Result (), ThreadError`):

```rock
> std::concurrency::thread::spawn_detached

background_work = !->
    "background work".println!

main = !->
    spawn_detached background_work
        <&> (_ !-> "launched background task".println!)
        <!> (err !-> %println "spawn failed: ", err)
```

Keep in mind that exiting `main` ends the whole process without waiting for detached threads. Whenever work *must* complete before the program exits, use `spawn` and `.join!`.

## Owned Captures and `Send`

Because a spawned thread can outlive the function that created it, the compiler enforces two safety contracts on the callable you pass to `spawn`:

1. **`Owned`**: the callable cannot borrow references to local stack variables that might be dropped while the thread is still running.
2. **`Send`**: any captured data and the thread's return value must be safe to move across thread boundaries.

Moving an owned value (like `String`, `Vec`, or `Arc`) into a worker closure satisfies both contracts cleanly:

```rock
> std::concurrency::thread::spawn

main = !->
    message = String::from "hello from worker"
    worker = -> message

    spawn worker
        >>- (.join!)
        <&> (!.println!)
        <!> (err !-> %println "thread failed: ", err)
```

Here `message` moves into `worker`, runs on the spawned thread, and moves back to `main` via `.join!`, where `<&> (!.println!)` prints it directly.
