# Managing Growing Projects with Packages and Modules

So far, every program we have written lived in a single `src/main.rk` file. As your projects grow, putting everything in one file quickly becomes hard to read and maintain. Rock gives you a clean module and package system to organize code into logical units, control what is public versus private, and share libraries across projects.

In this chapter, we'll cover:

1. **Packages and Dependencies** — configuring `[lib]` and `[[bin]]` targets in `rock.toml`, local path dependencies, and pinned GitHub dependencies.
2. **Defining Modules and Privacy** — splitting code into files with `mod` and exporting public interfaces with `<`.
3. **Imports, `cfg`, and Lints** — bringing paths into scope with `>`, platform-specific `cfg` blocks, and keeping code tidy with compiler lints.
