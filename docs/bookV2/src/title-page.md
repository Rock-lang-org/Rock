# The Rock Programming Language

*by The Rock Project Contributors*

This book is a progressive, beginner-friendly guide to programming in **Rock**. It walks you from your first "Hello, world!" program through ownership, data modeling, functional abstractions, concurrency, and systems programming — introducing each concept once, at the moment you need it.

```rock
enum Greeting
    Hello &Str
    Goodbye

message = greeting ->
    match greeting
        Greeting::Hello name => "Hello, " + name
        Greeting::Goodbye => "See you soon"

main = !->
    Greeting::Hello "Rock"
        |> message
        |> (!.println!)
```

The examples in this book target **Rock v0.8.1** and the matching standard library.
