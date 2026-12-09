# Recoverable Errors with `Result T, E`

In [Chapter 6](ch06-00-enums.md), we saw `Option T` for values that might simply be absent. When an operation can **fail with a reason**, Rock uses `Result T, E`:

```text
// Defined in the standard library (no need to write this yourself)
enum Result T, E
    Ok T
    Err E
```

- `Ok T` holds the successful value of type `T`.
- `Err E` holds the error value of type `E`.

`Result`, `Ok`, and `Err` are all in the prelude.

## Returning and Matching a `Result`

Here is a division function that reports division by zero instead of crashing:

```rock
divide: I64 -> I64 -> Result I64, &Str
divide = numerator, denominator ->
    if denominator == 0
    then Err "division by zero"
    else Ok (numerator / denominator)

main = !->
    match divide 10, 2
        Ok value => %println "10 / 2 = ", value
        Err message => %println "Error: ", message

    match divide 10, 0
        Ok value => %println "10 / 0 = ", value
        Err message => %println "Error: ", message
```

## Designing Domain Error Enums

Strings work for quick prototypes, but for real libraries and applications, define a dedicated **error enum**. That way callers can `match` on specific failure cases instead of parsing error messages, and you can implement `Show` so the error formats cleanly for users:

```rock
enum AgeError
    Empty
    Negative
    TooLarge

impl Show for AgeError
    @show = ->
        match *self
            AgeError::Empty => String::from "age was empty"
            AgeError::Negative => String::from "age cannot be negative"
            AgeError::TooLarge => String::from "age exceeds 150"

validate_age: I64 -> Result I64, AgeError
validate_age = age ->
    match age
        n if n < 0 => Err AgeError::Negative
        n if n > 150 => Err AgeError::TooLarge
        n => Ok n

main = !->
    match validate_age -5
        Ok valid => %println "Accepted: ", valid
        Err err => %println "Invalid age: ", err
```

## Fallible Conversions with `TryFrom` and `TryInto`

When a conversion between two types always succeeds, Rock's standard library uses `From` and `Into` (for example, `String::from "rock"`). When a conversion can fail — like parsing text into an `I64` — Rock provides `TryFrom` and `TryInto`, which return a `Result`:

```rock
> std::num::parse::ParseIntError

main = !->
    parsed: Result I64, ParseIntError = I64::try_from "123"
    bad: Result I64, ParseIntError = I64::try_from "12x"

    match parsed
        Ok n => %println "parsed: ", n
        Err e => %println "failed: ", e

    match bad
        Ok n => %println "parsed: ", n
        Err e => %println "failed: ", e
```

Unlike `.parse_i64!` (which returns `Option I64`), `I64::try_from` tells you *why* parsing failed (`Empty`, `InvalidDigit`, or `Overflow`).
