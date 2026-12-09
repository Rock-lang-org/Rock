# Transforming Fallible Values

Besides `match` and `?`, `Option` and `Result` provide consuming (`~@`) helper methods — called **combinators** — for common one-line transformations:

| Method | On `Option T` / `Result T, E` | What it does |
| --- | --- | --- |
| `.unwrap_or default` | Both | Returns the inner value, or `default` on `None` / `Err` |
| `.map f` | Both | Transforms the `Some` / `Ok` value with `f`, leaving `None` / `Err` untouched |
| `.map_err f` | `Result` | Transforms the `Err` value with `f`, leaving `Ok` untouched |
| `.and_then f` | Both | Chains another function that itself returns `Option` / `Result` |
| `.or fallback` | Both | Returns the first `Some` / `Ok`, or evaluates to `fallback` |
| `.ok_or err` | `Option` | Converts `Some v` → `Ok v` and `None` → `Err err` |

Here is a small example using `.unwrap_or`, `.map`, and `.ok_or`:

```rock
double: I64 -> I64
double = n -> n * 2

parse_port: &Str -> Result I64, &Str
parse_port = text ->
    raw = text.trim!.parse_i64! .ok_or "port must be an integer"?
    if raw < 1 || raw > 65535
    then Err "port out of range"
    else Ok raw

main = !->
    fallback = "bad".parse_i64! .unwrap_or 8080
    doubled = "21".parse_i64! .map double .unwrap_or 0
    %println "fallback = ", fallback, ", doubled = ", doubled

    match parse_port "8080"
        Ok port => %println "using port ", port
        Err msg => %println "error: ", msg
```

## Idiomatic Functional Error Pipelines

Once you're comfortable with `match`, `?`, and combinators, idiomatic Rock lets you express the same transformations with concise **functional operators** from the prelude — avoiding nested `match` blocks altogether:

| Operator | Meaning | Example |
| --- | --- | --- |
| `<&>` | Map the inner value (like `.map`) | `Some 21 <&> (* 2)` → `Some 42` |
| `>>-` | Chain a fallible step (like `.and_then`) | `raw >>- parse_port` |
| `<\|>` | Fallback if `None` / `Err` (like `.or`) | `primary <\|> fallback` |
| `!>` | Convert `Option` to `Result` (like `.ok_or`) | `maybe !> "missing"` |
| `\|>` | Pipe a value into the next function | `res \|> (!.println!)` |

```rock
check_range: I64 -> Result I64, &Str
check_range = port ->
    if port < 1 || port > 65535
    then Err "port out of range"
    else Ok port

parse_port_fp: &Str -> Result I64, &Str
parse_port_fp = text ->
    text.trim!.parse_i64!
        !> "port must be an integer"
        >>- check_range

main = !->
    chosen = (parse_port_fp "bad") <|> (parse_port_fp "8080")
    chosen
        <&> (+ 1)
        |> (!.println!)
```

Look how flat and readable `parse_port_fp` is: trim & parse → turn `None` into an `Err` with `!>` → validate range with `>>-`, and in `main`, fall back with `<|>`, increment with `<&>`, and print with `|>`.

For reference, here is the exact same pipeline written with plain method names (`.ok_or`, `.and_then`, `.or`, `.map`):

```rock
check_range: I64 -> Result I64, &Str
check_range = port ->
    if port < 1 || port > 65535
    then Err "port out of range"
    else Ok port

parse_port_words: &Str -> Result I64, &Str
parse_port_words = text ->
    text.trim!.parse_i64!
        .ok_or "port must be an integer"
        .and_then check_range

main = !->
    (parse_port_words "bad")
        .or (parse_port_words "8080")
        .map (+ 1)
        .println!
```

(We'll explore the full power behind these operators in [Chapter 12](ch12-03-pipelines.md) and [Chapter 15](ch15-02-functor-applicative-monad.md).)

## Early Exit vs. Continuing: `ControlFlow`

When writing custom loops or folds that need to signal "keep going with this state" versus "stop early with this result," the standard library provides `ControlFlow C, B` (with variants `ControlFlow::Continue C` and `ControlFlow::Break B`). Unlike `Result`, `ControlFlow` doesn't imply that stopping early is an error — just that you already found your answer.

## Choosing Between `match`, `?`, and Combinators

- Use **`?`** when a function has a sequence of fallible steps and wants to propagate errors upward.
- Use **combinators** (`.unwrap_or`, `.ok_or`, `.map`) for short, single-step defaults or conversions.
- Use **`match`** when you want to handle both the success and failure branches right where you are.

## Summary

You now have the full toolkit for structuring real Rock programs: structs, methods, enums, `match`, modules, packages, collections, and explicit error handling!

Next, in Part III, we'll learn how to eliminate duplication with **Generics and Traits** ([Chapter 10](ch10-00-generics-and-traits.md)), build a complete **Command-Line I/O Project** ([Chapter 11](ch11-00-io-project.md)), and unlock **Functional Rock** ([Chapter 12](ch12-00-functional-rock.md)).
