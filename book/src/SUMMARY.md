# Summary

[The Rock Programming Language](title-page.md)
[Introduction](ch00-00-introduction.md)

# Foundations

- [Getting Started](ch01-00-getting-started.md)
  - [Installation](ch01-01-installation.md)
  - [Hello, Rock!](ch01-02-hello-rock.md)
  - [Hello, `rock`!](ch01-03-hello-rock-cli.md)
- [Programming a Guessing Game](ch02-00-guessing-game.md)
- [Common Programming Concepts](ch03-00-common-programming-concepts.md)
  - [Bindings, Mutability, and Constants](ch03-01-bindings-and-mutability.md)
  - [Data Types](ch03-02-data-types.md)
  - [Functions](ch03-03-functions.md)
  - [Comments](ch03-04-comments.md)
  - [Control Flow](ch03-05-control-flow.md)
- [Understanding Ownership](ch04-00-understanding-ownership.md)
  - [What Is Ownership?](ch04-01-what-is-ownership.md)
  - [References and Borrowing](ch04-02-references-and-borrowing.md)
  - [The Slice Type](ch04-03-slices.md)

# Structuring Data and Programs

- [Using Structs to Structure Related Data](ch05-00-structs.md)
  - [Defining and Instantiating Structs](ch05-01-defining-structs.md)
  - [An Example Program Using Structs](ch05-02-example-structs.md)
  - [Method Syntax and Receiver Contracts](ch05-03-method-syntax.md)
- [Enums and Pattern Matching](ch06-00-enums.md)
  - [Defining an Enum](ch06-01-defining-an-enum.md)
  - [The `match` Control Flow Construct](ch06-02-match.md)
- [Managing Growing Projects with Packages and Modules](ch07-00-packages-and-modules.md)
  - [Packages and Dependencies](ch07-01-packages-and-dependencies.md)
  - [Defining Modules to Control Scope and Privacy](ch07-02-defining-modules.md)
  - [Bringing Paths into Scope with `>`, `cfg`, and Lints](ch07-03-imports-cfg-and-lints.md)
- [Common Collections](ch08-00-collections.md)
  - [Storing Lists of Values with `Vec T`](ch08-01-vectors.md)
  - [Storing UTF-8 Text with `String`](ch08-02-strings.md)
  - [Storing Keys and Values with `HashMap K, V`](ch08-03-hash-maps.md)
- [Error Handling](ch09-00-error-handling.md)
  - [Recoverable Errors with `Result T, E`](ch09-01-result-and-domain-errors.md)
  - [Propagating Errors with `?`](ch09-02-propagating-errors.md)
  - [Transforming Fallible Values](ch09-03-combinators-and-control-flow.md)

# Abstraction and Functional Rock

- [Generic Types, Traits, and Bounds](ch10-00-generics-and-traits.md)
  - [Generic Data Types and Functions](ch10-01-generic-types.md)
  - [Traits: Defining Shared Behavior](ch10-02-traits.md)
  - [Trait Bounds and Associated Types](ch10-03-bounds-and-associated-types.md)
- [An I/O Project: Building a Command-Line Tool](ch11-00-io-project.md)
  - [Accepting Command-Line Arguments](ch11-01-command-line-arguments.md)
  - [Reading a File](ch11-02-reading-a-file.md)
  - [Refactoring for Modularity and Error Handling](ch11-03-refactoring-modularity-and-errors.md)
  - [Searching and Formatting Output](ch11-04-searching-and-output.md)
- [Functional Rock: Closures, Currying, and Pipelines](ch12-00-functional-rock.md)
  - [Closures: Anonymous Functions That Capture Their Environment](ch12-01-closures.md)
  - [Partial Application and Functions as Values](ch12-02-partial-application.md)
  - [Data Pipelines](ch12-03-pipelines.md)

# Memory, Concurrency, and Higher-Level Abstractions

- [Smart Pointers and Resource Management](ch13-00-smart-pointers.md)
  - [Using `Box T` to Point to Data on the Heap](ch13-01-box.md)
  - [Treating Smart Pointers Like Regular References with `Deref`](ch13-02-deref.md)
  - [Running Code on Cleanup with `Drop`](ch13-03-drop.md)
  - [Reference-Counted Sharing with `Arc T`](ch13-04-arc.md)
- [Fearless Concurrency](ch14-00-concurrency.md)
  - [Using Threads to Run Code Simultaneously](ch14-01-threads.md)
  - [Shared-State Concurrency](ch14-02-shared-state.md)
  - [Atomics](ch14-03-atomics.md)
- [Higher-Kinded Types and Functional Abstractions](ch15-00-higher-kinded-types.md)
  - [Type Constructors and Kinds](ch15-01-type-constructors.md)
  - [`Functor`, `Bifunctor`, `Applicative`, and `Monad`](ch15-02-functor-applicative-monad.md)
  - [Flat Sequencing with `do` Notation](ch15-03-do-notation.md)
  - [`Foldable`, `RightFoldable`, and `Traversable`](ch15-04-foldable-and-traversable.md)

# Mastery and Systems Programming

- [Patterns and Matching (Deep Dive)](ch16-00-patterns.md)
  - [All the Places Patterns Can Be Used](ch16-01-places-for-patterns.md)
  - [Matching Through References and Destructuring](ch16-02-references-and-destructuring.md)
  - [Arrays, Slices, and Rest Patterns](ch16-03-arrays-slices-and-rest.md)
- [Advanced Features](ch17-00-advanced-features.md)
  - [Custom Operators](ch17-01-custom-operators.md)
  - [Declarative Macros](ch17-02-macros.md)
  - [Unsafe Rock and Raw Pointers](ch17-03-unsafe-rock.md)
  - [Foreign Function Interface (FFI)](ch17-04-ffi.md)
- [Final Project: Building a Multithreaded Web Server](ch18-00-final-project.md)
  - [Building a Single-Threaded Web Server](ch18-01-single-threaded.md)
  - [Turning It into a Multithreaded Server](ch18-02-multithreaded.md)
  - [Going Further: Exercise with `rock_http`](ch18-03-rock-http-exercise.md)

# Appendixes

- [Appendixes](appendix-00-appendixes.md)
  - [A - Syntax and Keywords Quick Reference](appendix-01-syntax.md)
  - [B - Standard Operators and Precedence](appendix-02-operators.md)
  - [C - Tooling, Editor Setup, and Diagnostics](appendix-03-tooling.md)
  - [D - The Standard Library Prelude and Common Traits](appendix-04-prelude.md)
  - [E - Current Compiler Limitations and Stability Notes](appendix-05-limitations.md)
  - [F - Learn Rock in Y Minutes](appendix-06-learn-rock-in-y-minutes.md)
