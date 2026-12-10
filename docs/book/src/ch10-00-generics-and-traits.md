# Generic Types, Traits, and Bounds

Every programming language has tools for handling the duplication of concepts. In Rock, two of the most powerful tools are **generics** (abstract stand-ins for concrete types or array lengths) and **traits** (shared behavior contracts that any type can implement).

You have already used both without thinking about it: `Option T`, `Result T, E`, `Vec T`, and `HashMap K, V` are all generic types, and `Show`, `Clone`, `Copy`, `Eq`, and `Read` are all traits. In this chapter, you'll learn how to define your own generics, traits, trait bounds, associated constants, and associated types — and how Rock compiles them with zero runtime overhead through monomorphization.
