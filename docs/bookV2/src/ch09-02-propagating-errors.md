# Propagating Errors with `?`

When a function performs several operations that can fail, writing nested `match` expressions for every single step quickly buries the happy path. Often, the right thing to do on an `Err` is simply to **return that error to the caller** and let the caller decide how to handle it. This is called *propagating* the error.

## A Shortcut for Propagation: `?`

Putting `?` after a `Result` expression does two things:

- If the value is `Ok v`, the `?` expression evaluates to `v` and execution continues.
- If the value is `Err e`, the `?` operator immediately returns `Err e` from the enclosing function.

Compare a function with three fallible steps using `?`:

```rock
> std::num::parse::ParseIntError

parse_and_add: &Str -> &Str -> Result I64, ParseIntError
parse_and_add = left, right ->
    a = I64::try_from left?
    b = I64::try_from right?
    Ok (a + b)

main = !->
    match parse_and_add "20", "22"
        Ok sum => %println "sum = ", sum
        Err err => %println "parse error: ", err

    match parse_and_add "20", "oops"
        Ok sum => %println "sum = ", sum
        Err err => %println "parse error: ", err
```

Look how clean `parse_and_add` is: if `left` fails to parse, `a = I64::try_from left?` returns that `Err` immediately before `right` is even touched. If both succeed, `a` and `b` are plain `I64` values ready to add.

## Using `?` with `Option`

The `?` operator works on `Option` too — as long as the enclosing function returns `Option`:

```rock
double_parsed: &Str -> Option I64
double_parsed = text ->
    number = text.trim!.parse_i64!?
    Some (number * 2)

main = !->
    match double_parsed "  21  "
        Some n => %println "doubled: ", n
        None => "could not parse".println!
```

## Where `?` Can Be Used

You can only use `?` inside a function whose return type is compatible with the value you're propagating:

- Use `?` on a `Result T, E` inside a function returning `Result U, E`.
- Use `?` on an `Option T` inside a function returning `Option U`.

If you have an `Option T` inside a function returning `Result`, convert it first with `.ok_or err` (covered next) before applying `?`.
