# Storing Lists of Values with `Vec T`

A **vector** (`Vec T`) stores any number of values of the same type `T` next to each other in memory. Unlike a fixed-size array `[T; N]`, a vector can grow as you push elements onto it.

## Creating and Updating a Vector

Create an empty vector with `Vec::new!`, or convert a fixed-size array with `Vec::from`:

```rock
main = !->
    mut scores: Vec I64 = Vec::new!
    scores.push 10
    scores.push 20
    scores.push 30

    from_array = Vec::from [1, 2, 3]
    %println "scores len = ", scores.len!, ", from_array len = ", from_array.len!
```

Notice that `scores` is marked `mut` because `push` takes a mutable receiver (`^@push`).

## Reading and Removing Elements

You can read elements by index (`stack[0]`), safely look up an index with `.get` (returning `Option &T`), or remove an element by index with `.swap_remove` (returning `Option T`):

```rock
main = !->
    mut stack = Vec::from [10, 20, 30]
    %println "first = ", stack[0]

    match stack.get 1
        Some value => %println "second = ", value
        None => "out of bounds".println!

    match stack.swap_remove 0
        Some removed => %println "removed: ", removed
        None => "empty".println!
```

You can also borrow a vector's elements as a slice with `.as_slice!` (returning `&[T]`), allowing any slice function from [Chapter 4](ch04-00-understanding-ownership.md) to work on a `Vec T` too.

## Iterating Over a Vector: Borrowing vs. Consuming

A `for` loop works with both borrowed and owned vectors, with an important ownership difference:

```rock
main = !->
    mut values = Vec::from [4, 5, 6]

    // Borrowing loop: yields `&I64`, leaving `values` usable afterward
    for value in &values
        %println "borrowed: ", value

    // Consuming loop: moves each element out of `values`
    for value in values
        %println "owned: ", value
```

After the second loop, `values` has been moved and can no longer be used. If you exit a consuming loop early with `break`, Rock automatically drops the remaining unvisited elements so nothing leaks.

## Transforming Elements with `map`

Vectors, fixed-size arrays, and borrowed slices all support `.map` to transform every element with a function:

```rock
double: I64 -> I64
double = n -> n * 2

main = !->
    nums = Vec::from [1, 2, 3]
    doubled = nums.map double
    for n in &doubled
        n.println!
```

When you drop a `Vec T`, Rock drops the vector and **every** element inside it automatically.
