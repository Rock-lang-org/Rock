# Introduction

Welcome to *The Rock Programming Language*, an introductory book about Rock.

Rock is a compiled, statically typed, expression-oriented programming language designed to combine three qualities that rarely live together comfortably:

1. **Readable, low-ceremony syntax**: Indentation delimits blocks instead of curly braces, function calls use spaces and commas, and type inference handles the routine details while still checking every type before your program runs.
2. **Systems-level control without a garbage collector**: Like Rust, Rock uses ownership and borrowing to manage memory deterministically at compile time. You get fast native executables without runtime pauses or manual `free` calls.
3. **First-class functional programming**: Functions are ordinary values, currying and partial application are built into the syntax, and higher-kinded types let you write expressive, reusable abstractions when you need them.

## Who This Book Is For

This book assumes that you have written code in *some* programming language before, though it does not assume which one. Whether you are coming from Python, JavaScript, Rust, Haskell, C, or Go, we will explain every Rock concept from the ground up.

You do not need prior experience with systems programming, ownership, or functional programming. When a concept is new — like borrowing, pattern matching, or higher-kinded types — we will start with *why* it exists before showing *how* to write it.

## How to Use This Book

This book is meant to be read in order, from front to back. Later chapters build directly on earlier ones, and each concept has a single home so you won't have to wade through repeated explanations.

You will find two kinds of chapters in this book:

- **Concept chapters** teach one aspect of Rock in depth, building small, focused examples one step at a time.
- **Project chapters** put several chapters together to build a real program:
  - **[Chapter 2](ch02-00-guessing-game.md)** builds an interactive *Guessing Game* to give you a feel for writing and running Rock right away.
  - **[Chapter 11](ch11-00-io-project.md)** builds a command-line file-search tool to practice I/O, modules, collections, and error handling.
  - **[Chapter 18](ch18-00-final-project.md)** builds a multithreaded HTTP server from scratch using TCP sockets and threads.

As you read, try typing the examples yourself, changing a line, and seeing what happens. When the compiler rejects a program, read its error message carefully — Rock's diagnostics are designed to be a helpful partner, not an obstacle. Sometimes this book will intentionally show you code that *doesn't* compile so you can see the compiler catch a bug before the program ever runs.

Let's get started!
