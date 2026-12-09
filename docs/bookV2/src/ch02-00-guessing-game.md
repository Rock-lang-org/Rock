# Programming a Guessing Game

Let's jump into Rock by working through a hands-on project together! This chapter introduces you to a few common Rock concepts by showing you how to use them in a real program. You'll learn about bindings, functions, `match`, methods, loops, and reading user input. In the following chapters, we'll explore each of these ideas in detail. In this chapter, you'll just practice the fundamentals.

We'll implement a classic beginner programming problem: a guessing game. Here's how it works: the program picks a secret number between 1 and 100, then prompts the player to enter a guess. After a guess is entered, the program tells the player whether the guess is too low or too high. If the guess is correct, the game prints a congratulatory message along with how many attempts it took, and exits.

## Setting Up a New Project

To set up a new project, go to your `projects` directory from Chapter 1 and create a new project using `rock`:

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
> std::io::stdin
> std::io::Read

read_line = ->
    mut input = stdin!
    mut buffer: [U8; 128] = [0; 128]
    match input.read (&mut buffer)
        Ok count =>
            if count <= 0
                None
            else
                String::from_utf8 (&buffer[..count])
        Err _ => None

main = !->
    "Guess the number!".println!
    "Please input your guess:".println!

    match read_line!
        Some line => %println "You guessed: ", line.trim!
        None => "Could not read input.".println!
```

There is a lot going on in this short program! Let's walk through it line by line, knowing that we'll unpack every piece thoroughly in later chapters.

First, to read from standard input, we bring `stdin` and the `Read` capability into scope from the standard library:

```rock
> std::io::stdin
> std::io::Read
```

In Rock, `>` imports items from another module (we'll cover modules and imports in Chapter 7). A small set of common types and helpers — like `String`, `Option`, `Result`, `Some`, `None`, `Ok`, `Err`, and `%println` — are already available everywhere automatically through the *prelude*.

Next, we define a small helper function `read_line = ->` that takes no arguments and returns an `Option String` (either `Some` text or `None` if reading failed or reached end-of-file):

```rock
    mut input = stdin!
    mut buffer: [U8; 128] = [0; 128]
```

- `stdin!` calls the zero-argument `stdin` function to get a handle to standard input. We mark `input` with `mut` because reading from it mutates its internal state.
- `buffer` is a fixed-size array of 128 bytes (`[U8; 128]`), initialized to all zeroes (`[0; 128]`). We also mark it `mut` because `input.read` will write bytes into it.

Then we call `input.read (&mut buffer)`:

```rock
    match input.read (&mut buffer)
        Ok count =>
            if count <= 0
                None
            else
                String::from_utf8 (&buffer[..count])
        Err _ => None
```

- `&mut buffer` passes a *mutable reference* to `buffer` so `read` can fill it with the bytes you typed without taking ownership of the array (Chapter 4).
- `input.read` returns a `Result` — either `Ok count` (the number of bytes read) or `Err` (an I/O error). We use `match` to handle both outcomes (Chapters 6 and 9).
- When `count` is positive, `&buffer[..count]` slices just the bytes that were actually read, and `String::from_utf8` turns those bytes into a valid UTF-8 `String` wrapped in `Option`.

Finally, in `main`:

```rock
    match read_line!
        Some line => %println "You guessed: ", line.trim!
        None => "Could not read input.".println!
```

We call `read_line!`, match on whether we got `Some line` or `None`, strip the trailing newline with `.trim!`, and print the guess using `%println`.

Test it out with `rock run`:

```text
Guess the number!
Please input your guess:
42
You guessed: 42
```

Great! We can read user input.

## Comparing the Guess to the Secret Number

Next, let's pick a secret number, convert the user's text into a number, and compare the two. Update `main` in `src/main.rk`:

```rock
> std::io::stdin
> std::io::Read

read_line = ->
    mut input = stdin!
    mut buffer: [U8; 128] = [0; 128]
    match input.read (&mut buffer)
        Ok count =>
            if count <= 0
                None
            else
                String::from_utf8 (&buffer[..count])
        Err _ => None

main = !->
    secret = 42

    "Guess the number (1 to 100)!".println!
    "Please input your guess:".println!

    match read_line!
        None => "Could not read input.".println!
        Some line =>
            match line.trim!.parse_i64!
                None => "Please type a valid number!".println!
                Some guess =>
                    %println "You guessed: ", guess
                    match guess.cmp (&secret)
                        Ordering::Less => "Too small!".println!
                        Ordering::Greater => "Too big!".println!
                        Ordering::Equal => "You win!".println!
```

Let's look at the two new parts here:

1. **Parsing text into an integer**: `line.trim!.parse_i64!` trims whitespace (including the `\n` from pressing Enter) and parses the text into an `I64` (a 64-bit signed integer). Because the user might type `"hello"` instead of `"42"`, `parse_i64!` returns an `Option I64`: `Some guess` if it succeeded, or `None` if it wasn't a valid integer.
2. **Comparing two numbers**: `guess.cmp (&secret)` compares `guess` with a reference to `secret` and returns an `Ordering` value, which is one of three variants: `Ordering::Less`, `Ordering::Greater`, or `Ordering::Equal`. The `match` expression checks each variant in turn and runs the matching arm.

Run the program with `rock run` and try a few different inputs — a low number, a high number, `42`, and a non-number like `abc`.

## Allowing Multiple Guesses with Looping

Right now the player only gets one shot. Let's wrap the guessing logic in a `loop` so the player can keep guessing until they find the secret number, and let's count how many attempts it takes:

```rock
> std::io::stdin
> std::io::Read

read_line = ->
    mut input = stdin!
    mut buffer: [U8; 128] = [0; 128]
    match input.read (&mut buffer)
        Ok count =>
            if count <= 0
                None
            else
                String::from_utf8 (&buffer[..count])
        Err _ => None

main = !->
    secret = 42
    attempts = 0

    "Guess the number (1 to 100)!".println!

    loop
        "Please input your guess:".println!

        line = match read_line!
            Some text => text
            None =>
                "Input closed. Goodbye!".println!
                break

        guess = match line.trim!.parse_i64!
            Some number => number
            None =>
                "Please type a valid number!".println!
                continue

        attempts = attempts + 1

        match guess.cmp (&secret)
            Ordering::Less => "Too small!".println!
            Ordering::Greater => "Too big!".println!
            Ordering::Equal =>
                %println "You win in ", attempts, " attempts!"
                break
```

Look how much cleaner this version is too! Notice a subtle and powerful Rock feature we just used: **`match` is an expression that produces a value**.

```rock
        guess = match line.trim!.parse_i64!
            Some number => number
            None =>
                "Please type a valid number!".println!
                continue
```

Instead of nesting `match` inside `match`, we bind `guess` directly to the result of the `match`:

- If parsing succeeds (`Some number`), the `match` evaluates to `number`, which gets bound to `guess`.
- If parsing fails (`None`), we print a friendly message and execute `continue`, which jumps straight back to the top of the `loop` to ask for another guess without incrementing `attempts`.
- When the player guesses right (`Ordering::Equal`), we print the attempt count and execute `break` to exit the `loop` and end the program.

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
You win in 3 attempts!
```

## Summary

Congratulations! You've built a complete, interactive Rock program from scratch.

Along the way, you got a first look at:

- Bringing standard library items into scope with `>`
- Defining helper functions (`read_line = ->`)
- Bindings and `mut`
- Reading bytes with references (`&mut buffer`) and slices (`&buffer[..count]`)
- Handling `Option`, `Result`, and `Ordering` with `match`
- Looping with `loop`, `continue`, and `break`

If some of those details felt unfamiliar, don't worry — that's completely expected! Starting in Chapter 3, we'll step back and learn each of Rock's foundational concepts carefully, one at a time.
