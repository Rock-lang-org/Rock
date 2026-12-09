# Refactoring for Modularity and Error Handling

Right now `main` is doing everything: parsing arguments, opening files, and printing errors. Following a clean separation of concerns makes our code easier to read, reuse, and extend:

1. Move argument parsing, configuration, and search logic into a library target (`src/lib.rk`).
2. Keep `Config`'s fields private behind a `Config::build` constructor so invalid configurations cannot be constructed directly.
3. Keep `src/main.rk` thin and functional: chain `Config::build`, `run`, and error reporting with `>>-` and `<!>`.

## Updating `rock.toml`

Add a `[lib]` section to `rock.toml` alongside `[[bin]]`:

```toml
[crate]
name = "rockgrep"
version = "0.1.0"

[lib]

[[bin]]
```

## Extracting `Config` and `AppError` into `src/lib.rk`

Let's define a `Config` struct with private fields and an `AppError` enum so every failure mode has a clear type:

```rock
// src/lib.rk
> std::io::fs::read_to_string
> std::io::IoError

< struct Config
    query: String
    file_path: String

< enum AppError
    NotEnoughArgs
    Io IoError

impl Show for AppError
    @show = ->
        match *self
            AppError::NotEnoughArgs => String::from "Usage: rockgrep <query> <file_path>"
            AppError::Io err => %format "I/O error: ", err

impl Config
    new: String -> String -> Config
    new = query, file_path -> Config
        query: query
        file_path: file_path

    build: &[String] -> Result Config, AppError
    build = args ->
        if args.len! < 3
        then Err AppError::NotEnoughArgs
        else Ok (Config::new args[1].clone!, args[2].clone!)

    @query: &Str
    @query = -> self.query.as_str!

    @file_path: &Str
    @file_path = -> self.file_path.as_str!

report_loaded: &Str -> String -> ()
report_loaded = path, contents !->
    %println "Loaded ", contents.len!, " bytes from ", path

run: Config -> Result (), AppError
< run = config ->
    path = config.file_path!
    read_to_string path
        <!> AppError::Io
        <&> report_loaded path, _
```

Look how cleanly `<!> AppError::Io` converts `Result String, IoError` into `Result String, AppError` without any `match` boilerplate, and `report_loaded path, _` uses a call hole `_` ([Chapter 12](ch12-02-partial-application.md)) so we don't need a wrapper lambda!

## Keeping `src/main.rk` Thin and Functional

Now `src/main.rk` is a single readable pipeline:

```rock
// src/main.rk
> std::env::args
> rockgrep::Config
> rockgrep::run

main = !->
    arguments = args!
    Config::build arguments.as_slice!
        >>- run
        <!> (!.println!)
```

Run `rock check` and `rock run -- frog poem.txt` to verify everything builds cleanly. Next, let's implement the actual line-by-line search functionally!
