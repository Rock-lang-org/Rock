# Searching and Formatting Output

Now let's write the search functions inside `src/lib.rk` the functional Rock way: split the file into lines with `.lines!`, keep only matching lines with `.filter`, and print every match with `for_each`! Let's also support an optional `-i` flag for case-insensitive search.

## Implementing `search` and `search_case_insensitive`

Update `src/lib.rk`:

```rock
// src/lib.rk
> std::io::fs::read_to_string
> std::io::IoError

< struct Config
    query: String
    file_path: String
    ignore_case: Bool

< enum AppError
    NotEnoughArgs
    Io IoError

impl Show for AppError
    @show = ->
        match *self
            AppError::NotEnoughArgs => String::from "Usage: rockgrep [-i] <query> <file_path>"
            AppError::Io err => %format "I/O error: ", err

impl Config
    new: String -> String -> Bool -> Config
    new = query, file_path, ignore_case -> Config
        query: query
        file_path: file_path
        ignore_case: ignore_case

    build: &[String] -> Result Config, AppError
    build = args ->
        match args
            [_, flag, query, file_path, ..] if flag.as_str! == "-i" =>
                Ok (Config::new query.clone!, file_path.clone!, true)
            [_, query, file_path, ..] =>
                Ok (Config::new query.clone!, file_path.clone!, false)
            _ => Err AppError::NotEnoughArgs

    @query: &Str
    @query = -> self.query.as_str!

    @file_path: &Str
    @file_path = -> self.file_path.as_str!

    @ignore_case: Bool
    @ignore_case = -> self.ignore_case

search: &Str -> &Str -> Vec String
< search = query, contents ->
    contents
        .lines!
        .filter (.contains query)

search_case_insensitive: &Str -> &Str -> Vec String
< search_case_insensitive = query, contents ->
    needle = query.to_lowercase!
    contents
        .lines!
        .filter (.to_lowercase!.contains needle.as_str!)

find_matches: &Config -> String -> Vec String
find_matches = config, contents ->
    if config.ignore_case!
    then search_case_insensitive config.query!, contents.as_str!
    else search config.query!, contents.as_str!

print_lines: Vec String -> ()
print_lines = lines !->
    for_each lines, (!.println!)

run: Config -> Result (), AppError
< run = config ->
    read_to_string config.file_path!
        <!> AppError::Io
        <&> find_matches &config, _
        <&> print_lines
```

Look how expressive `search`, `search_case_insensitive`, and `run` are:

- Zero manual mutable accumulator vectors — `.lines!.filter (...)` expresses the exact intent in two lines.
- `run` reads as a straight data pipeline: read file → map `IoError` into `AppError` with `<!>` → find matching lines with `<&>` → print them with `<&> print_lines`.

## Running `rockgrep`

Try a case-sensitive search:

```sh
rock run -- frog poem.txt
```

Output:

```text
How public, like a frog
```

Now try a case-insensitive search with `-i`:

```sh
rock run -- -i to poem.txt
```

Output:

```text
Are you nobody, too?
How dreary to be somebody!
To tell your name the livelong day
To an admiring bog!
```

## Summary

You've built a clean, modular, functional CLI tool in Rock! Notice how naturally everything we've learned fit together: `std::env`, `std::io::fs`, `rock.toml` `[lib]` + `[[bin]]`, private struct fields with `::new` / `::build`, custom error enums, `<!>`, `<&>`, `>>-`, `.filter`, and `for_each`.

Next, in [Chapter 12](ch12-00-functional-rock.md), we'll dive deep into Rock's **functional programming** toolbox — closures, currying, call holes, sections, and data pipelines!
