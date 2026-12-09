# `Functor`, `Bifunctor`, `Applicative`, and `Monad`

Rock's standard prelude provides four classic type-constructor traits that capture common patterns across `Option`, `Result`, `Vec`, and your own generic containers.

## `Functor`: Mapping Inside Any Context

A `Functor` (`F _: Functor`) is any container whose inner value(s) can be transformed with `fmap` while keeping the outer shape intact:

```rock
map_any: M -> F A -> F B where F _: Functor, M: FnMut A, B
map_any = mapper, value -> fmap mapper, value

main = !->
    opt = map_any (+ 1), (Some 41)
    list = map_any (* 2), (Vec::from [1, 2, 3])
    %println opt, " | ", list
```

The exact same `map_any` function works on `Option I64` (producing `Some(42)`) and on `Vec I64` (producing `[2, 4, 6]`), and on `Result I64, &Str` (fixing the error type via `Result _, &Str`)! You can also write `fmap` as a method (`value.fmap mapper`) or with the infix operators `<$>` (`mapper <$> value`) and `<&>` (`value <&> mapper`).

## `Bifunctor`: Mapping Both Sides

For two-parameter constructors like `Result` (`F _, _: Bifunctor`), `Bifunctor` lets you map over *both* type parameters with `bimap`, or map just the second parameter (like `Result`'s error type) with `<!>`:

```rock
main = !->
    bad: Result I64, I64 = Err 404
    tagged = bad <!> (code -> %format "HTTP ", code)
    %println tagged
```

## `Applicative`: Lifting and Applying Wrapped Functions

`Applicative` extends `Functor` with two operations:

- `pure value` wraps a plain value in the default context (`Some value`, `Ok value`, `[value]`).
- `ap wrapped_fn, wrapped_val` (or `wrapped_fn <*> wrapped_val`) applies a function inside a context to a value inside the same context.

```rock
add_curried: I64 -> I64 -> I64
add_curried = a, b ~> a + b

main = !->
    sum = (add_curried <$> Some 20) <*> Some 22
    %println sum
```

If either `Option` is `None`, the whole expression evaluates cleanly to `None`; if both are `Some`, it produces `Some(42)`.

## `Monad`: Sequencing Dependent Steps

Sometimes the next step depends on the *result* of the previous step and itself returns a wrapped value (such as another `Option` or `Result`). `Monad` provides `bind` (and the infix operator `>>-`) to chain those dependent steps without nesting `Option (Option T)`:

```rock
half_even: I64 -> Option I64
half_even = n ->
    if n % 2 == 0
    then Some (n / 2)
    else None

main = !->
    result = Some 20
        >>- half_even
        >>- half_even
        <&> (+ 1)
        |> (!.println!)
```

Notice how writing functional operators on indented continuation lines forms a clean **multiline pipeline** — much easier to read than nesting parentheses around operators! In plain method names, the exact same chain is:

```rock
half_even: I64 -> Option I64
half_even = n ->
    if n % 2 == 0
    then Some (n / 2)
    else None

main = !->
    (Some 20)
        .and_then half_even
        .and_then half_even
        .map (+ 1)
        .println!
```

Here `20` → `Some 10` → `Some 5` → `Some 6`, printed directly. If any step returns `None`, the chain short-circuits immediately.

Chaining several `>>-` calls with lambdas can still get nested when later steps need earlier values — which is why Rock gives us **`do` notation**, covered next!
