# Appendix C: Tooling, Editor Setup, and Diagnostics

## `rock` Commands

| Command | Purpose |
| --- | --- |
| `rock new <name>` | Create a new binary project with `rock.toml` and `src/main.rk` |
| `rock check` | Type-check and borrow-check all targets without codegen/linking |
| `rock build` | Compile all `[lib]` and `[[bin]]` targets (`--release`, `--target TRIPLE`) |
| `rock run` | Build and execute a binary (`--bin NAME`, `--release`, `-- <args>`) |
| `rock format` | Format source tokens cleanly while preserving `cfg` branches |
| `rock expand` | Print macro-expanded Rock source for inspection |
| `rock clean` | Remove the `build/` directory and cached dependency artifacts |

### Lint Flags

Pass `-A` (allow), `-W` (warn), or `-D` (deny as error) to `rock check`, `rock build`, `rock run`, or `rockc` for `unused_variables`, `unused_imports`, `dead_code`, or the `unused` group (for example, `rock check -D unused`).

### Linker and Performance Environment Variables

- **`ROCK_FUSE_LD`**: On Linux, `rockc` automatically uses `mold` or `lld` when available on `PATH` for faster linking. Set `ROCK_FUSE_LD` to select or disable a specific linker.
- **`ROCK_TIME_PHASES=1`**: Prints per-phase compiler timings.

## `rockup` Toolchain Management

```sh
rockup self update          # Update rockup itself
rockup install v0.8.2       # Install a specific release
rockup default v0.8.2       # Set the global default toolchain
rockup show                 # Show active toolchain
```

## Cross-Target Inspection

Run `rockc --print cfg` to see the active `cfg` key/value pairs for your host target, or pass `--target <triple>` (such as `x86_64-unknown-linux-gnu`, `aarch64-apple-darwin`, `x86_64-apple-darwin`, or `x86_64-pc-windows-msvc`).

## Editor Support (`rock-lsp` and Tree-Sitter)

`rockup` installs `rock-lsp` alongside `rock` and `rockc`. `rock-lsp` provides:

- Live type-checking and borrow-checking diagnostics per package target
- Inferred type hints for unannotated local bindings
- Hover types and go-to-definition

Connect your editor's LSP client to `rock-lsp` inside any directory containing `rock.toml`. Syntax highlighting is powered by the official `tree-sitter-rock` grammar.

## `no_std` Packages

By default, `rock` links the standard library matching your active toolchain and imports its prelude automatically. To build a package without the standard library, set `no_std = true` in `rock.toml`.
