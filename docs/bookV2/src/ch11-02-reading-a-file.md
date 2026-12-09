# Reading a File

In your `rockgrep` project root, create a sample file named `poem.txt`:

```text
I'm nobody! Who are you?
Are you nobody, too?
Then there's a pair of us - don't tell!
They'd banish us, you know.

How dreary to be somebody!
How public, like a frog
To tell your name the livelong day
To an admiring bog!
```

## Reading a Whole UTF-8 File

The easiest way to read an entire UTF-8 text file into a `String` is `std::io::fs::read_to_string`. It handles short reads, interrupted system calls, and UTF-8 validation automatically, returning `Result String, IoError`:

```rock
> std::env::args
> std::io::fs::read_to_string

main = !->
    arguments = args!
    if arguments.len! < 3
        "Usage: rockgrep <query> <file_path>".println!
        return

    query = &arguments[1]
    file_path = &arguments[2]
    %println "Searching for '", query, "' in ", file_path

    match read_to_string file_path.as_str!
        Ok contents =>
            %println "With text:\n", contents
        Err error =>
            %println "Could not read file: ", error
```

Run it with `rock run -- frog poem.txt` and you'll see the entire poem printed out. Try passing a filename that doesn't exist, too — `IoError` implements `Show`, so you get a clear diagnostic message right away.

## Streaming Bytes with `File`, `Read`, `Write`, and `|>>`

For very large or binary files where you don't want to load everything into memory at once, `std::io::fs::File` implements the `Read` and `Write` traits (`File::open`, `File::create`, `File::append`), and `Drop` closes the file descriptor automatically when it goes out of scope.

The standard prelude also provides the stream-copy operator `|>>`, which copies all bytes from any `Read` source to any `&Write` destination:

```rock
> std::io::fs::File
> std::io::IoError
> std::io::stdout

copy_file_to_stdout: &Str -> Result I64, IoError
copy_file_to_stdout = path ->
    file = File::open path?
    out = stdout!
    file |>> &out

main = !->
    match copy_file_to_stdout "poem.txt"
        Ok bytes => %println "Copied ", bytes, " bytes"
        Err err => %println "Copy error: ", err
```

For `rockgrep`, reading the file with `read_to_string` is ideal. Now let's refactor our growing `main.rk` into a clean library and binary!
