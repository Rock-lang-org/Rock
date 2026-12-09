# Defining Modules to Control Scope and Privacy

Inside a crate, **modules** let you split code across multiple files and hide internal helper details behind a clean public API.

## File-Backed Modules

Suppose your `src/` directory looks like this:

```text
src/
├── main.rk
└── math.rk
```

In `src/math.rk`, write your helper functions and prefix anything you want other modules to see with `<` (think of `<` as an arrow pointing *out* of the module — exporting):

### `math.rk`

```rock
square: I64 -> I64
< square = n -> n * n

helper: I64 -> I64
helper = n -> n + 1
```

In `src/main.rk`, load the module with `mod math` and call the exported function using `math::square`:

### `main.rk`

```rock
mod math

main = !->
    %println math::square 7
```

- `square` is prefixed with `<`, so `main.rk` can call `math::square 7`.
- `helper` has no `<`, so it is **private** to `math.rk`. Trying to call `math::helper` from `main.rk` is a compile-time error.

You can also export an item on a separate line (`< square`) after its definition if you prefer keeping exports grouped together.

## Directory Modules

When a module grows large enough to have submodules of its own, turn `math.rk` into a directory with a `mod.rk` entry point:

```text
src/
├── main.rk
└── math/
    ├── mod.rk
    └── stats.rk
```

Inside `src/math/mod.rk`, declare the submodule with `mod stats` (or `< mod stats` to make the submodule itself visible outside `math`).

## Visibility on Structs and Enums

Privacy works cleanly on custom types too:

- **Structs**: Prefixing a struct with `<` makes the type public, while each field remains **private by default** unless you also mark that field with `<`:

```rock
< struct Account
    < owner: String
    balance: I64

impl Account
    open: String -> I64 -> Account
    open = owner, initial -> Account
        owner: owner
        balance: initial

    @balance: I64
    @balance = -> self.balance

main = !->
    acct = Account::open (String::from "Ada"), 100
    %println acct.owner, ": ", acct.balance!
```

This lets you keep invariants private (like `balance`) and expose only controlled methods for modifying them.

- **Enums**: Prefixing an enum with `<` exports the enum and makes all of its variants accessible through the enum path (for example, `colors::Color::Red`).

> **Tip:** Avoid naming a local `mod` the same name as a dependency in `rock.toml` — the compiler rejects that collision so paths are never ambiguous.
