# Control Flow

The ability to run some code depending on whether a condition is true, and to run some code repeatedly while a condition holds, are basic building blocks in most programming languages. In Rock, the core control-flow constructs are `if` expressions and three kinds of loops: `loop`, `while`, and `for`.

## `if` Expressions

An `if` expression lets you branch your code depending on a `Bool` condition:

```rock
main = ->
    number = 3

    if number < 5
    then "condition was true".println!
    else "condition was false".println!
```

Notice that `else` aligns with the `if` it belongs to, and the condition must be a `Bool` — Rock will not automatically treat non-zero numbers as `true`.

When a branch needs multiple statements (or an indented block), omit `then` and indent the branch body directly under `if` and `else`:

```rock
main = ->
    temperature = -5

    if temperature < 0
        "Freezing!".println!
        "Wear a coat.".println!
    else
        "Above freezing.".println!
```

You can chain multiple conditions with `else if`:

```rock
main = ->
    number = 6

    if number % 4 == 0
    then "number is divisible by 4".println!
    else if number % 3 == 0
    then "number is divisible by 3".println!
    else if number % 2 == 0
    then "number is divisible by 2".println!
    else "number is not divisible by 4, 3, or 2".println!
```

### Using `if` as an Expression

Because `if` is an expression, you can use it on the right-hand side of a binding. For short one-line conditionals, Rock also supports `if condition then a else b`:

```rock
main = ->
    condition = true
    number = if condition then 5 else 6
    %println "The value of number is: ", number
```

Multi-line `if`/`else` blocks work as expressions too, with both branches returning values of the same type:

```rock
classify: I64 -> &Str
classify = score ->
    if score >= 90
    then "excellent"
    else if score >= 70
    then "passing"
    else "needs practice"

main = ->
    classify 85 .println!
```

## Repetition with Loops

Rock has three loop constructs: `loop`, `while`, and `for`.

### Repeating Code with `loop`

`loop` runs a block of code forever until you explicitly stop it with `break`. You can also skip to the next iteration early with `continue`:

```rock
main = ->
    counter = 0

    loop
        counter = counter + 1
        if counter == 2
            continue
        %println "counter = ", counter
        if counter == 4
            break
```

This prints `counter = 1`, `counter = 3`, and `counter = 4`.

### Conditional Loops with `while`

A `while` loop checks a condition before each iteration and runs the body as long as that condition is `true`:

```rock
main = ->
    number = 3

    while number != 0
        %println number, "!"
        number = number - 1

    "LIFTOFF!".println!
```

### Looping Through Ranges and Arrays with `for`

A `for` loop iterates cleanly over every item in a range or collection without needing a manual index variable:

```rock
main = ->
    // Exclusive range: 1, 2, 3, 4
    for n in 1..5
        %println "exclusive: ", n

    // Inclusive range: 1, 2, 3, 4, 5
    for n in 1..=5
        %println "inclusive: ", n
```

You can also iterate directly over the elements of an array:

```rock
main = ->
    scores = [10, 20, 30, 40, 50]

    for score in scores
        %println "score = ", score
```

Using `for` is both safer and clearer than indexing with a `while` loop because you cannot accidentally go past the end of the array.

## Summary

You made it through Rock's core building blocks: bindings, `mut`, `const`, scalar and compound types, functions, comments, `if`, and loops!

To practice what you've learned before moving on, try writing small programs to:

- Convert temperatures between Fahrenheit and Celsius.
- Compute the $n$th Fibonacci number using a loop and using recursion.

Next, we'll tackle Rock's most important — and most rewarding — concept: **ownership**.
