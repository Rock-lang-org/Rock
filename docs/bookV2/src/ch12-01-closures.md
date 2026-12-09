# Closures: Anonymous Functions That Capture Their Environment

A **closure** (or *lambda*) is an anonymous function you can create inline and save in a binding or pass directly to another function. Unlike top-level functions, closures can **capture** values from the scope where they are defined.

## Writing a Closure

Closure syntax uses the same `params -> body` arrow you already know from functions:

```rock
main = !->
    double = x -> x * 2
    add = a, b -> a + b

    %println double 21
    %println add 10, 32
```

Closures shine when passed directly to higher-order methods like `.map`:

```rock
main = !->
    nums = Vec::from [1, 2, 3, 4]
    squares = nums.map (n -> n * n)
    for sq in &squares
        sq.println!
```

## Capturing the Environment

A closure can read, mutate, or take ownership of bindings from its enclosing scope. Rock **infers** how each variable is captured based on how the closure uses it and whether the closure outlives the current scope:

```rock
make_adder: I64 -> (I64 -> I64)
make_adder = offset ->
    value -> value + offset

main = !->
    add_five = make_adder 5
    %println add_five 10
    %println add_five 37
```

Because `value -> value + offset` is returned from `make_adder`, Rock moves `offset` into the closure so the returned closure owns its environment cleanly. Owned captures are automatically dropped when the closure itself goes out of scope — even if the closure is never called.

## The Callable Traits: `Fn`, `FnMut`, and `FnOnce`

When you write a generic function that accepts a closure, constrain it with one of three standard callable traits (all in the prelude):

| Trait | How the closure uses captures | Can be called... |
| --- | --- | --- |
| `Fn Args, Ret` | Only reads captures (shared borrow) | Any number of times |
| `FnMut Args, Ret` | Mutates captured bindings | Any number of times (requires `mut`) |
| `FnOnce Args, Ret` | May move/consume an owned capture | At least once (consumes the closure) |

Every `Fn` also implements `FnMut`, and every `FnMut` implements `FnOnce`.

```rock
apply_twice: F -> I64 -> I64 where F: FnMut I64, I64
apply_twice = mut f, value ->
    first = f value
    f first

main = !->
    mut step = 0
    mut bump = n ->
        step = step + 1
        n + step

    result = apply_twice &mut bump, 10
    %println "result = ", result
    %println "one more = ", bump 10
```

Notice two helpful details here:

- Passing `&mut bump` lets `apply_twice` call our mutable closure repeatedly while keeping `bump` owned by `main`.
- For multi-argument callable bounds, group the argument types in a tuple (such as `Fn (I64, I64), I64`), and use `()` for zero-argument callables (`FnOnce (), String`).
