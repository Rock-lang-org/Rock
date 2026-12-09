# All the Places Patterns Can Be Used

Patterns appear in four places across Rock:

1. **`match` arms** — can match *refutable* patterns (patterns that might fail to match, like `Some x` or `0`), because later arms handle the remaining cases.
2. **Local bindings** — `(a, b) = (1, 2)` or `[first, second] = [10, 20]`.
3. **Function parameters** — destructuring a tuple directly in the parameter list.
4. **`for` loops** — destructuring each element as you iterate.

```rock
sum_pair: (I64, I64) -> I64
sum_pair = (left, right) -> left + right

main = !->
    pairs = [(1, 2), (3, 4), (5, 6)]
    for (x, y) in pairs
        %println sum_pair (x, y)
```

## Irrefutable vs. Refutable Patterns

- An **irrefutable** pattern always matches every possible value of its type (such as a binding `x`, a tuple `(a, b)`, or a fixed-length array `[first, second]`). Bindings, function parameters, and `for` loops require irrefutable patterns.
- A **refutable** pattern might fail to match some values (such as `Some x`, `0`, or a slice pattern `[first, second]` when the slice might be empty). Use `match` whenever a pattern is refutable.
