# Hello, `rock`!

`rock` is Rock's build system and project manager. Most Rock programmers use `rock` for every project because it handles the routine tasks for you: building your code, linking the standard library, managing dependencies, formatting source files, and running your executable.

## Creating a Project with `rock new`

Navigate back to your `projects` directory and create a new project:

```sh
cd ~/projects
rock new hello_rock
cd hello_rock
```

The first command creates a new directory called `hello_rock` with three files inside:

```text
hello_rock/
├── .gitignore
├── rock.toml
└── src/
    └── main.rk
```

Open `rock.toml` in your editor. It looks like this:

```toml
[crate]
name = "hello_rock"
version = "0.1.0"

[[bin]]
```

This file is your project's *manifest*, written in TOML format:

- `[crate]` holds metadata about your package: its `name` and `version`.
- `[[bin]]` tells `rock` that this package produces an executable binary whose entry point is `src/main.rk`.

Now open `src/main.rk`:

```rock
main = !->
    "Hello, Rock!".println!
```

`rock new` generated the exact "Hello, Rock!" program we looked at in the previous section.

## Building and Running a Project

From inside the `hello_rock` directory, run:

```sh
rock run
```

`rock run` compiles your code and executes the resulting binary in one step. You should see:

```text
Hello, Rock!
```

If you only want to compile the executable without running it, use:

```sh
rock build
```

This places the compiled binary inside the `build/` directory and prints its path.

## Fast Feedback with `rock check`

While you are editing code, you often want to know whether your program still compiles without waiting for code generation and linking. Use:

```sh
rock check
```

`rock check` runs the full type checker and borrow checker across your project and reports any errors or warnings, making it much faster than `rock build` during day-to-day development.

## Building for Release

By default, `rock build` and `rock run` compile in **debug** mode: compilation is fast, and safety checks such as integer overflow traps stay enabled. When your program is ready to ship or benchmark, pass `--release`:

```sh
rock build --release
rock run --release
```

Release builds take longer to compile because the compiler optimizes the generated machine code, making the resulting executable significantly faster.

## Formatting Your Code

Rock includes a built-in formatter that keeps indentation and spacing consistent without changing what your code means:

```sh
rock format
```

Run it whenever you want to tidy up your project's source files.

## Recap

You now have a working Rock installation and know the everyday `rock` workflow:

- `rock new <name>` creates a new project.
- `rock check` verifies your code quickly without linking.
- `rock build` compiles your project (`--release` for optimizations).
- `rock run` builds and runs your program in one step.
- `rock format` formats your source files.

Next, let's put this workflow to work by building a small interactive game!
