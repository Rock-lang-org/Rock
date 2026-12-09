# An I/O Project: Building a Command-Line Tool

This chapter is a recap of the many skills you've learned so far — and an exploration of a few more standard library features (`std::env` and `std::io::fs`). We'll build a command-line tool that searches a text file for lines containing a query string: our own mini version of `grep`, called **`rockgrep`**.

By the end of this chapter, you'll have practiced:

- Accepting command-line arguments with `std::env::args!`
- Reading files safely with `std::io::fs::read_to_string`
- Organizing a project into a `[lib]` library and a `[[bin]]` binary
- Handling errors cleanly with a custom error enum and `?`
- Processing UTF-8 lines with `String`, `&Str`, and `Vec`
