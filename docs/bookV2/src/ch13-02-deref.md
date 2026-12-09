# Treating Smart Pointers Like Regular References with `Deref`

In the previous section, we wrote `*boxed` to read the `I64` inside a `Box I64`, just as if `boxed` were an ordinary `&I64` reference. That works because `Box T` implements the `Deref` trait.

## Implementing `Deref` on Your Own Type

Let's build a minimal wrapper struct `MyBox T` and implement `Deref` for it:

```rock
struct MyBox T
    value: T

impl MyBox T
    new: T -> MyBox T
    new = value -> MyBox
        value: value

impl Deref for MyBox T
    type Target = T
    @* = -> &self.value

main = !->
    x = 5
    y = MyBox::new x
    %println "x == *y: ", x == *y
```

Look at the `Deref` implementation:

- `type Target = T` is an associated type naming the inner value's type.
- `@* = -> &self.value` defines what happens when you write `*y`: Rock borrows the inner value (`&T`) and dereferences it.

For smart pointers that also allow mutating their inner value through `*y = new_value`, implement `DerefMut` (which defines `^@*` returning `&mut Self::Target`). You'll see `Deref` and `DerefMut` again in [Chapter 14](ch14-00-concurrency.md) when working with `MutexGuard`.
