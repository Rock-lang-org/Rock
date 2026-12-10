![Rock](assets/rock-banner.png)

[![Book](https://github.com/Rock-lang-org/Rock/actions/workflows/book.yml/badge.svg?branch=master)](https://github.com/Rock-lang-org/Rock/actions/workflows/book.yml)
[![Discord](https://img.shields.io/discord/990627124236939314.svg)](https://discord.gg/f6skPNB96J)

[GitHub Releases](https://github.com/Rock-lang-org/Rock/releases) | [Changelog](CHANGELOG.md) | [Examples](examples/)

<h3 align="center"><a href="https://rock-lang-org.github.io/Rock/">Website</a> · <a href="https://rock-lang-org.github.io/Rock/book/">Read the Book</a> · <a href="https://rock-lang-org.github.io/Rock/book/appendix-06-learn-rock-in-y-minutes.html">Learn Rock in Y Minutes</a></h3>

**A native language with a functional style and explicit ownership.**

Rock is a statically typed, indentation-delimited language that compiles to native code through LLVM. It combines type inference, algebraic data types, pattern matching, traits, higher-kinded types, `do` notation, and user-defined operators with Rust-style ownership and borrowing.

> Rock is experimental: syntax, standard library APIs, and tooling can change, and compiler bugs remain.

## Install

`rockup` installs and manages the matching `rock` CLI, `rockc` compiler, `rock-lsp` language server, and standard library. Prebuilt releases are available for **Linux x86_64**, **macOS** (Apple Silicon & Intel), and **Windows x64** (a C linker is required: `build-essential` on Ubuntu, `xcode-select --install` on macOS, or Visual Studio Build Tools on Windows).

**Linux / macOS:**

```sh
curl --proto '=https' -fsSL https://github.com/Rock-lang-org/Rock/releases/latest/download/install.sh | sh
```

**Windows (PowerShell):**

```powershell
& ([scriptblock]::Create((irm https://github.com/Rock-lang-org/Rock/releases/latest/download/install.ps1)))
```

Restart your shell (or run `. "${ROCKUP_HOME:-$HOME/.rockup}/env"`), then verify:

```sh
rock --version
rockup list
```

## Quick Start

Create and run a new project with the `rock` CLI:

```sh
rock new hello-rock
cd hello-rock
rock run
```

Common commands: `rock build`, `rock run --release`, `rock build -D unused`, `rock expand`, `rock clean`.

## Examples

### Pipelines, Currying, and Pattern Matching

```haskell
enum Shape
    Circle I64
    Rect I64, I64
impl Shape
    @area = ->
        match @
            Shape::Circle r => 3 * r * r
            Shape::Rect w, h => w * h

scale = factor, value ~> factor * value

main = !->
    Shape::Rect 3, 4
        |> (.area!)
        |> scale 2
        |> (+ 1)
        |> (.println!)
```

### Fallible Sequencing with `do` Notation

```haskell
divide = a, b ->
    if b == 0
    then Err "division by zero"
    else Ok a / b

ratio_sum = x, y, denom -> do
    a <- divide x, denom
    b <- divide y, denom
    pure a + b

main = !->
    ratio_sum 40, 20, 5 .println!
    ratio_sum 40, 20, 0 .println!
```

## Documentation

- **[The Rock Programming Language](https://rock-lang-org.github.io/Rock/book/)**: the complete guide from getting started to ownership, higher-kinded types, and systems programming.
- **[Learn Rock in Y Minutes](https://rock-lang-org.github.io/Rock/book/appendix-06-learn-rock-in-y-minutes.html)**: a fast tour of Rock's syntax and features in one page.
- **[Tooling, Editor Setup, and Diagnostics](https://rock-lang-org.github.io/Rock/book/appendix-03-tooling.html)**: CLI flags, lint levels, and LSP setup.
- **[Current Limitations](https://rock-lang-org.github.io/Rock/book/appendix-05-limitations.html)**: known prototype constraints and gaps.
- **[Examples](examples/)**: standalone programs in this repository.

## Contributing & Build From Source

Questions, bug reports, and pull requests are welcome on [GitHub Issues](https://github.com/Rock-lang-org/Rock/issues) and [Discord](https://discord.gg/f6skPNB96J).

Building the compiler from source requires Rust/Cargo, Git, a C toolchain, and **LLVM 18** static libraries (on Ubuntu 24.04: `sudo apt install git llvm-18-dev libpolly-18-dev libzstd-dev libxml2-dev zlib1g-dev libffi-dev libedit-dev libncurses-dev build-essential` and `export LLVM_SYS_180_PREFIX=/usr/lib/llvm-18`):

```sh
git clone --branch develop https://github.com/Rock-lang-org/Rock.git
cd Rock
cargo build --release
target/release/rockup dev std package --path std --sysroot target/release
target/release/rockup install dev --path target/release
target/release/rockup default dev
```

Run compiler tests with Cargo:

```sh
cargo test -p rock-lib
cargo test -p rockup
```

See [docs/book/checks/README.md](docs/book/checks/README.md) for book and documentation checks, and [docs/releases.md](docs/releases.md) for release packaging.

## License

See the repository metadata and [licenses/](licenses/) for third-party notices.
