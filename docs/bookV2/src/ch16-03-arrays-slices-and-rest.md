# Arrays, Slices, and Rest Patterns

Array and slice patterns check both the **length** and the **elements** of a sequence. Use `..` to ignore any remaining elements, or `..name` to bind the remaining elements (at most one rest pattern per bracket):

```rock
score: &[I64] -> I64
score = values ->
    match values
        [] => 0
        [only] => *only
        [first, ..middle, last] => *first + middle.len! + *last

main = !->
    items = Vec::from [1, 2, 3, 4]
    %println score items.as_slice!
```

Here, for `[1, 2, 3, 4]`:

- `first` is `&1`, `last` is `&4`, and `middle` is the borrowed sub-slice `&[2, 3]` (length `2`), so `score` returns `1 + 2 + 4 = 7`.
- Shorter slices match `[]` or `[only]` safely without out-of-bounds indexing.

On an owned fixed-size array, `..middle` binds an owned fixed-size array of the remaining elements:

```rock
main = !->
    [first, ..middle, last] = [10, 20, 30, 40]
    %println first, " | ", middle[0], ",", middle[1], " | ", last
```

## Summary

Patterns unify destructuring, borrowing, and length-checked slice matching across `match`, bindings, parameters, and `for` loops.

Next, in **[Chapter 17](ch17-00-advanced-features.md)**, we'll explore Rock's **Advanced Features**: custom operators, declarative `%` macros, `unsafe` Rock, and Foreign Function Interface (FFI)!
