# Custom Operators

In Rock, operators are not magical compiler hardcodings: even `+`, `|>`, and `+=` are declared in the standard library (or your own code and dependencies) as ordinary functions or trait methods with a declared precedence.

## Compound Assignment Operators

The standard library provides compound assignment operators (`+=`, `-=`, `*=`, `/=`, `%=`, `&=`, `|=`, `^=`, `<<=`, and `>>=`), backed by `std::ops` traits (`AddAssign`, `SubAssign`, `ShrAssign`, etc.). They work on mutable bindings and indexed places (via `IndexMut`):

```rock
main = !->
    mut total = 4
    total += 2 * 3
    total >>= 1
    %println "total = ", total

    mut counts = [10, 20, 30]
    counts[1] += 5
    %println "counts[1] = ", counts[1]
```

You can implement `AddAssign` (or any other `std::ops` trait) for your own custom types so `+=` works naturally on them too.

## Declaring a Custom Infix Operator

Use `infix <precedence> <symbol>` with a precedence from `0` to `255` (function application has precedence `8`), then define a function or trait method with that symbol:

```rock
infix 9 %%

%%: I64 -> I64 -> I64
%% = left, right -> left - right

main = !->
    %println 40 %% 2
```

## Trait-Selected Operators

Making an operator a trait method lets different types supply their own implementations:

```rock
infix 9 <+>

struct Vec2
    x: I64
    y: I64

impl Vec2
    new: I64 -> I64 -> Vec2
    new = x, y -> Vec2
        x: x
        y: y

    @x: I64
    @x = -> self.x

    @y: I64
    @y = -> self.y

trait AddVec Rhs
    @<+>: &Rhs -> Vec2

impl AddVec Vec2 for Vec2
    @<+> = other -> Vec2::new (self.x + other.x), (self.y + other.y)

main = !->
    a = Vec2::new 1, 2
    b = Vec2::new 3, 4
    c = a <+> &b
    %println c.x!, ", ", c.y!
```

> **Note:** Duplicate `infix` declarations for the same operator symbol are compile-time errors — even across dependencies — so operator precedence is always unambiguous. See [Appendix B](appendix-02-operators.md) for all standard operator precedences.
