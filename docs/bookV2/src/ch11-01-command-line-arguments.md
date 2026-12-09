# Accepting Command-Line Arguments

Let's create a new project with `rock`:

```sh
cd ~/projects
rock new rockgrep
cd rockgrep
```

Our goal is to run `rockgrep` with two arguments — a search string and a file path:

```sh
rock run -- frog poem.txt
```

Everything after `--` is forwarded by `rock run` directly to your compiled program as command-line arguments.

## Reading Arguments with `std::env::args!`

Rock's standard library provides `std::env::args!`, which returns a `Vec String` containing the program's command-line arguments. Just like in C and Rust, `args[0]` is the name/path of the executable itself, so the user's arguments start at index `1`.

Open `src/main.rk` and write:

```rock
> std::env::args

main = !->
    arguments = args!
    if arguments.len! < 3
        "Usage: rockgrep <query> <file_path>".println!
        return

    query = &arguments[1]
    file_path = &arguments[2]
    %println "Searching for '", query, "' in ", file_path
```

Test it out:

```sh
rock run -- frog poem.txt
```

You should see:

```text
Searching for 'frog' in poem.txt
```

Next, let's create `poem.txt` and read its contents!
