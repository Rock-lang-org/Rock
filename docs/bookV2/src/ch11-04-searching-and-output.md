# Searching and Formatting Output

Now let's write the search function inside `src/lib.rk`. We'll split the file's contents into lines using `.lines!`, check each line with `.contains`, and return a `Vec String` of all matching lines. Let's also support an optional `-i` flag for case-insensitive search!

## Implementing `search` and `search_case_insensitive`

Update `src/lib.rk`:

```rock
// src/lib.rk
> std::io::fs::read_to_string
> std::io::IoError

< struct Config
    < query: String
    < file_path: String
    < ignore_case: Bool

< enum AppError
    NotEnoughArgs
    Io IoError

impl Show for AppError
    @show = ->
        match *self
            AppError::NotEnoughArgs => String::from "Usage: rockgrep [-i] <query> <file_path>"
            AppError::Io err => %format "I/O error: ", err

impl Config
    build: &[String] -> Result Config, AppError
    build = args ->
        if args.len! >= 4 && args[1].as_str! == "-i"
            return Ok (Config
                query: args[2].clone!
                file_path: args[3].clone!
                ignore_case: true)
        if args.len! < 3
            return Err AppError::NotEnoughArgs
        Ok (Config
            query: args[1].clone!
            file_path: args[2].clone!
            ignore_case: false)

search: &Str -> &Str -> Vec String
< search = query, contents ->
    mut results: Vec String = Vec::new!
    for line in contents.lines!
        if line.contains query
            results.push line
    results

search_case_insensitive: &Str -> &Str -> Vec String
< search_case_insensitive = query, contents ->
    needle = query.to_lowercase!
    mut results: Vec String = Vec::new!
    for line in contents.lines!
        if line.to_lowercase!.contains needle.as_str!
            results.push line
    results

run: &Config -> Result (), AppError
< run = config ->
    contents = match read_to_string config.file_path.as_str!
        Ok text => text
        Err err => return Err (AppError::Io err)

    matches = if config.ignore_case
        search_case_insensitive config.query.as_str!, contents.as_str!
    else
        search config.query.as_str!, contents.as_str!

    for line in &matches
        line.println!
    Ok ()
```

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

You've built a clean, modular, real-world CLI tool in Rock! Notice how naturally everything we've learned fit together: `std::env`, `std::io::fs`, `rock.toml` `[lib]` + `[[bin]]`, structs, enums, `Show`, `Result`, `Vec`, and UTF-8 `String` methods.

Next, in **Chapter 12**, we'll explore Rock's **functional programming** features — closures, currying, call holes, sections, and data pipelines!
