# Enums and Pattern Matching

In this chapter, we'll look at *enumerations*, also referred to as *enums*. Enums allow you to define a type by listing its possible *variants*. Where structs group related fields together (a rectangle has *both* a width *and* a height), enums express that a value is **one of** a fixed set of possibilities (a shape is *either* a circle *or* a rectangle).

We'll start by defining enums with and without data payloads, then look at Rock's built-in `Option` enum (which replaces `null`), and finally explore the `match` expression for branching cleanly on enum variants.
