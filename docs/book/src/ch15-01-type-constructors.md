# Type Constructors and Kinds

Think of the difference between a **complete type** and a **type constructor**:

- `I64`, `String`, and `Option I64` are *complete types* — you can have a runtime value of those types.
- `Option` and `Vec` by themselves are *type constructors* — each waits for **one** type argument to become a complete type.
- `Result` is a *binary type constructor* — it waits for **two** type arguments (`T` and `E`).

We can visualize their "shapes" (called **kinds**) like this:

```text
I64            : Type
Option         : Type -> Type
Vec            : Type -> Type
Result         : Type -> Type -> Type
Result _, E    : Type -> Type
```

Notice the last line: **`Result _, E`**. Putting an underscore `_` in the first slot fixes the error type to `E` while leaving the success slot open. That turns a two-argument constructor (`Result`) into a one-argument constructor (`Type -> Type`), just like `Option` or `Vec`!

In Rock traits and `where` bounds, you write `F _` for a one-argument constructor (like `Option`, `Vec`, or `Result _, E`) and `F _, _` for a two-argument constructor (like `Result`).

Next, let's see what you can actually *do* with `F _`!
