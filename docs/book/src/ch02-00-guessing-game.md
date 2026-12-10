# Programming a Guessing Game

Let's jump into Rock by working through a hands-on project together! This chapter introduces you to a few common Rock concepts by showing you how to use them in a real program. You'll learn about bindings, functions, `match`, methods, functional pipelines, and reading user input. In the following chapters, we'll explore each of these ideas in detail. In this chapter, you'll just practice the fundamentals.

We'll implement a classic beginner programming problem: a guessing game. Here's how it works: the program picks a secret number between 1 and 100, then prompts the player to enter a guess. After a guess is entered, the program tells the player whether the guess is too low or too high. If the guess is correct, the game prints a congratulatory message along with how many attempts it took, and exits.

## Setting Up a New Project

To set up a new project, go to your `projects` directory from [Chapter 1](ch01-00-getting-started.md) and create a new project using `rock`:

```sh
cd ~/projects
rock new guessing_game
cd guessing_game
```

Check that everything builds and runs:

```sh
rock run
```

You should see `Hello, Rock!`. Now open `src/main.rk` — we'll build our game there one step at a time.

## Reading a Guess from the User

The first part of the guessing game needs to ask for user input, read a line from the keyboard, and display it back to make sure it looks right. Replace the contents of `src/main.rk` with the following:

```rock
> std::io::read_line

main = !->
    "Guess the number!".println!
    "Please input your guess:".println!

    read_line!
        <&> line -> %println "You guessed: ", line.trim!
        <!> _ -> "Could not read input.".println!
```

Let's walk through this short program line by line, knowing that we'll unpack every piece thoroughly in later chapters:

- `> std::io::read_line` imports `read_line` from the standard library ([Chapter 7](ch07-00-packages-and-modules.md)). A small set of common types and helpers — like `String`, `Option`, `Result`, `Some`, `None`, `Ok`, `Err`, and `%println` — are already available everywhere automatically through the *prelude*.
- `read_line!` reads one UTF-8 line from standard input and returns a `Result String, IoError` — either `Ok line` or `Err error` ([Chapter 9](ch09-00-error-handling.md)).
- `<&>` runs on the `Ok` value: we strip the trailing newline with `.trim!` and print the guess with `%println`.
- `<!>` runs on the `Err` value if reading failed.

Test it out with `rock run`:

```text
Guess the number!
Please input your guess:
42
You guessed: 42
```

Great! We can read user input.

## Comparing the Guess to the Secret Number

Next, let's pick a secret number, convert the user's text into a number, and compare the two. Instead of nesting one `match` inside another, idiomatic Rock chains fallible steps cleanly with functional operators (`<!>`, `>>-`, `!>`, `<&>`):

```rock
> std::io::read_line

parse_guess: String -> Result I64, &Str
parse_guess = line ->
    line.trim!.parse_i64! !> "Please type a valid number!"

describe_guess: I64 -> I64 -> &Str
describe_guess = secret, guess ~>
    match guess.cmp (&secret)
        Ordering::Less => "Too small!"
        Ordering::Greater => "Too big!"
        Ordering::Equal => "You win!"

main = !->
    secret = 42

    "Guess the number (1 to 100)!".println!
    "Please input your guess:".println!

    read_line!
        <!> _ -> "Could not read input."
        >>- parse_guess
        <&> describe_guess secret
        <&> (.println!)
        <!> (.println!)
```

Look how clean and flat that pipeline is — **not a single `match` in `main`**:

1. **`read_line! <!> _ -> "Could not read input."`**: reads a line and maps any `IoError` into a user-friendly `&Str`.
2. **`>>- parse_guess`**: trims whitespace, parses the digits into `Option I64`, and converts `None` into `Err "Please type a valid number!"` with `!>`.
3. **`<&> describe_guess secret`**: transforms `Ok guess` into a feedback message (`Result &Str, &Str`) using our curried `describe_guess` (`~>`).
4. **`<&> (.println!)`** and **`<!> (.println!)`**: print the message on the `Ok` path or the `Err` path respectively.

(We'll explore functional operators in depth in [Chapter 9](ch09-03-combinators-and-control-flow.md), [Chapter 12](ch12-03-pipelines.md), and [Chapter 15](ch15-02-functor-applicative-monad.md).)

Run the program with `rock run` and try a few different inputs — a low number, a high number, `42`, and a non-number like `abc`.

## Allowing Multiple Guesses (The Functional Way)

Right now the player only gets one shot. Instead of mutating a counter inside an imperative `loop` with `break` and `continue`, idiomatic functional Rock (just like Haskell) expresses repeated rounds as a **recursive function** `play secret, attempts` — zero mutable state, zero `loop`, and zero nested `match`:

```rock
> std::io::read_line

parse_guess: String -> Result I64, &Str
parse_guess = line ->
    line.trim!.parse_i64! !> "Please type a valid number!"

check_order: Ordering -> Result (), &Str
check_order = order ->
    match order
        Ordering::Equal => Ok ()
        Ordering::Less => Err "Too small!"
        Ordering::Greater => Err "Too big!"

win = attempts -> _ ->
    %println "You win in ", attempts, " attempts!"

retry = secret, attempts -> message ->
    message.println!
    play secret, attempts

play: I64 -> I64 -> ()
play = secret, attempts !->
    "Please input your guess:".println!
    next = attempts + 1
    read_line!
        <!> _ -> "Could not read input."
        >>- parse_guess
        <&> (.cmp &secret)
        >>- check_order
        <&> win next
        <!> retry secret, next

main = ->
    "Guess the number (1 to 100)!".println!
    play 42, 0
```

Look how purely functional the entire game loop is:

- `check_order` turns `Ordering::Equal` into `Ok ()` (win!) and `Less`/`Greater` into `Err` hints.
- `play` is a single operator pipeline: read → map I/O errors (`<!>`) → parse (`>>-`) → compare (`<&> (.cmp &secret)`) → check (`>>- check_order`) → celebrate on `Ok` (`<&> win next`) or print the hint and recurse on `Err` (`<!> retry secret, next`)!

### Reading the Pipeline in Plain Words

Every operator in `play` is just a concise spelling for an ordinary method name on `Result` (`<!>` is `.map_err`, `>>-` is `.and_then`, and `<&>` is `.map`). Written with plain method names, the exact same `play` function reads like this:

<!-- no-compile -->
```rock
play: I64 -> I64 -> ()
play = secret, attempts !->
    "Please input your guess:".println!
    next = attempts + 1
    read_line!
        .map_err _ -> "Could not read input."
        .and_then parse_guess
        .map (.cmp &secret)
        .and_then check_order
        .map (win next)
        .map_err (retry secret, next)
```

Both versions do the exact same thing, and in release builds the compiler optimizes them to essentially the same machine code — use the plain method names whenever you're still learning the symbols, and the operators once they feel natural!

Run `rock run` and play a round:

```text
Guess the number (1 to 100)!
Please input your guess:
20
Too small!
Please input your guess:
oops
Please type a valid number!
Please input your guess:
60
Too big!
Please input your guess:
42
You win in 4 attempts!
```

## Summary

Congratulations! You've built a complete, interactive Rock program from scratch.

Along the way, you got a first look at:

- Bringing standard library items into scope with `>`
- Reading lines from standard input with `std::io::read_line`
- Defining small, composable functions (`parse_guess`, `check_order`, `play`)
- Chaining `Result` and `Option` values with functional operators (`<!>`, `>>-`, `<&>`, `!>`)
- Comparing values with `.cmp` and matching `Ordering`

If some of those details felt unfamiliar, don't worry — that's completely expected! Starting in [Chapter 3](ch03-00-common-programming-concepts.md), we'll step back and learn each of Rock's foundational concepts carefully, one at a time.
