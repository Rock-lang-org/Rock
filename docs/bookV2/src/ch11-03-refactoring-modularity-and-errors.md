# Refactoring for Modularity and Error Handling

Right now `main` is doing everything: parsing arguments, opening files, and printing errors. Following a clean separation of concerns makes our code easier to read, reuse, and extend:

1. Move argument parsing, configuration, and search logic into a library target (`src/lib.rk`).
2. Keep `src/main.rk` thin: parse arguments, call `rockgrep::run`, and report any error cleanly.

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

Let's define a `Config` struct to hold our parsed arguments and an `AppError` enum so every failure mode has a clear type:

```rock
// src/lib.rk
> std::io::fs::read_to_string
> std::io::IoError

< struct Config
    < query: String
    < file_path: String

< enum AppError
    NotEnoughArgs
    Io IoError

impl Show for AppError
    @show = ->
        match *self
            AppError::NotEnoughArgs => String::from "Usage: rockgrep <query> <file_path>"
            AppError::Io err => %format "I/O error: ", err

impl Config
    build: &[String] -> Result Config, AppError
    build = args ->
        if args.len! < 3
            return Err AppError::NotEnoughArgs
        Ok (Config
            query: args[1].clone!
            file_path: args[2].clone!)

run: &Config -> Result (), AppError
< run = config ->
    contents = match read_to_string config.file_path.as_str!
        Ok text => text
        Err err => return Err (AppError::Io err)

    %println "Loaded ", contents.len!, " bytes from ", config.file_path
    Ok ()
```

## Keeping `src/main.rk` Thin

Now `src/main.rk` delegates the real work to our library:

```rock
// src/main.rk
> std::env::args
> rockgrep::Config
> rockgrep::run

main = !->
    arguments = args!
    config = match Config::build arguments.as_slice!
        Ok cfg => cfg
        Err err =>
            err.println!
            return

    match run &config
        Ok _ => return
        Err err => err.println!
```

Run `rock check` and `rock run -- frog poem.txt` to verify everything builds cleanly. Next, let's implement the actual line-by-line search!
