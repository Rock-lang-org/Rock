# Hello, Rock!

Now that you have Rock installed, it's time to write your first Rock program. It's traditional when learning a new language to write a small program that prints a greeting to the screen, so let's do the same here.

## Writing Your First Program

Rock source files always end with the `.rk` extension. In your terminal, create a `projects` directory to keep your work organized, and create a `hello_world` directory inside it:

```sh
mkdir -p ~/projects/hello_world
cd ~/projects/hello_world
```

Inside `hello_world`, create a file named `main.rk` with the following contents:

```rock
main = !->
    "Hello, Rock!".println!
```

Save the file. We'll run it using Rock's project tool in the very next section, so for now let's take a close look at those two lines — they already show you three core traits of Rock's syntax.

## Anatomy of a Rock Program

Look at the first line, `main = !->`.

This defines a function named `main`. The `main` function is special: it is always the first code that runs in every executable Rock program.

- `=` binds the name `main` to its definition.
- `!->` starts a function body that takes no parameters, runs for its side effects (such as printing to the screen), and produces no meaningful return value. When `main` finishes, your program exits cleanly with status `0`.

Now look at the second line, `"Hello, Rock!".println!`.

Notice three things here:

1. **Indentation defines blocks.** Rock does not use curly braces `{}` to group code. Because `"Hello, Rock!".println!` is indented four spaces under `main = !->`, it belongs to the body of `main`. Consistent four-space indentation is the Rock convention.
2. **Method calls use a dot.** `"Hello, Rock!"` is a piece of text, and `.println!` calls the `println` operation on it to print the text followed by a newline.
3. **A trailing `!` calls a zero-argument function or method.** Whenever you call a function or method that takes no arguments, you put `!` at the end so Rock knows you want to *call* it now rather than refer to the function itself.

You can also print multiple values on one line using `%println`, which joins its arguments and prints them with a trailing newline:

```rock
main = !->
    %println "Hello, ", "Rock!"
```

The `%` prefix marks `println` as a *macro* — a built-in helper that can accept any number of arguments. For now, you can treat `%println` as a convenient way to print text and values; we will learn how macros work in [Chapter 17](ch17-00-advanced-features.md).

In the next section, we'll create a proper project with `rock` and run our code!
