# Bringing Paths into Scope with `>`, `cfg`, and Lints

Writing full paths like `std::collections::hash_map::HashMap` every time gets noisy fast. The `>` keyword (think of `>` as an arrow pointing *in* — importing) brings a path into the current module's scope.

## Importing Paths with `>`

```rock
> std::io::stdin
> std::io::stdout

main = !->
    _in = stdin!
    _out = stdout!
```

Once imported, you can refer to `stdin` and `stdout` directly by their short names. Unresolved imports are always compile-time errors — even if you never reference the imported name — so typos are caught right away.

### Glob Imports

To import all exported items from a module, use `*`:

### `greetings.rk`

```rock
hello: () -> &Str
< hello = -> "Hello, Rock!"
```

### `main.rk`

```rock
mod greetings
> greetings::*

main = !->
    hello!.println!
```

If an explicit import and a glob import both provide the same name, the **explicit import wins**. (Note that exported macros are never imported by globs; they always require an explicit import, which we'll revisit in [Chapter 17](ch17-00-advanced-features.md).)

### Re-Exporting with `<`

A library module can import an internal item and immediately re-export it as part of its own public API using `<` — for example, writing `mod stats` followed by `< stats::average` inside `src/math/mod.rk`. Now callers can write `> mylib::math::average` without knowing or caring about the internal `stats` submodule.

## Target-Specific Code with `cfg`

Sometimes a module needs different implementations on Linux, macOS, and Windows. A module-level `cfg(...)` block keeps the indented declarations beneath it **only** when the condition matches the target being compiled:

```rock
cfg(target_family = "unix")
    platform_name = -> "Unix-like OS"

cfg(target_family = "windows")
    platform_name = -> "Windows"

main = !->
    platform_name!.println!
```

On inactive targets, the declarations disappear before any files are loaded or imports resolved. Supported keys are:

- `target_os`: `"linux"`, `"macos"`, `"windows"`
- `target_family`: `"unix"`, `"windows"`
- `target_arch`: `"x86_64"`, `"aarch64"`
- `target_env`: `"gnu"`, `"msvc"`, `""`

You can combine conditions with `all(...)`, `any(...)`, and `not(...)`, or nest `cfg` blocks. Unknown keys or values are compile errors on every target, so a typo can never silently disable code. To inspect or target another platform, use `rockc --print cfg` or `rock build --target <triple>`.

## Keeping Code Clean with Compiler Lints

As projects grow, it's easy to leave behind unused bindings, imports, or private helpers. Rock checks for three built-in lints automatically:

- `unused_variables`
- `unused_imports`
- `dead_code` (visibility-aware: exported library items aren't flagged)

Prefix an intentionally unused binding with `_` (such as `_count`) to silence the warning. You can also control lint levels on the command line with `-A` (allow), `-W` (warn), and `-D` (deny as error) on `rock check`, `rock build`, and `rock run`:

```sh
rock check -D unused
```

## Summary

You now have everything you need to structure real multi-file Rock projects: `rock.toml` manifests, local and GitHub dependencies, `mod` / `<` / `>` for encapsulation, `cfg` for cross-platform modules, and compiler lints to keep your codebase clean.

Next, let's explore Rock's built-in **collections**: `Vec T`, `String`, and `HashMap K, V`!
