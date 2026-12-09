# Packages and Dependencies

A **package** is a directory containing a `rock.toml` manifest. A package can contain:

- At most one **library target** (`[lib]`, defaulting to `src/lib.rk`) — reusable code meant to be imported by binaries or other packages.
- Any number of **binary targets** (`[[bin]]`, with the default binary at `src/main.rk` and additional named binaries at `src/bin/<name>.rk`) — executable programs with a `main` function.

## A Package with a Library and Multiple Binaries

Here is a manifest for a package that provides a shared library alongside two executable tools:

```toml
[crate]
name = "toolkit"
version = "0.1.0"

[lib]

[[bin]]
name = "toolkit"

[[bin]]
name = "inspector"
```

When you run `rock build`, `rock` builds the library and all binaries declared in `rock.toml`. To run a specific binary, pass `--bin`:

```sh
rock run --bin inspector
```

A binary inside the same package imports items from its own `[lib]` using the package name (for example, `> toolkit::format_report`).

## Adding Local Path Dependencies

When you have two packages side by side on disk — say, a reusable `geometry` library and an `app` executable — add a `[dependencies]` table to `app/rock.toml`:

```toml
[crate]
name = "app"
version = "0.1.0"

[[bin]]

[dependencies]
geometry = { path = "../geometry" }
```

The dependency package (`geometry`) must declare a `[lib]` target. When you run `rock build` or `rock run` inside `app/`, `rock` automatically builds `geometry` as a library artifact and makes `geometry::...` available to import in `app`.

## Adding Pinned GitHub Dependencies

To depend on a Rock library hosted on GitHub, specify its `git` URL and pin it to an exact 40-character commit hash (`rev`):

```toml
[dependencies]
rock_http = { git = "https://github.com/Rock-lang-org/rock_http", rev = "0123456789abcdef0123456789abcdef01234567" }
```

Pinning to an exact `rev` guarantees reproducible builds: `rock` fetches and caches the verified checkout under `build/git/` and reuses it on subsequent builds.
