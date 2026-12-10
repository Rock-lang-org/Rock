# Higher-Kinded Types and Functional Abstractions

Ordinary generics ([Chapter 10](ch10-00-generics-and-traits.md)) let you write a function that works on *any value type* `T` — such as `I64`, `String`, or `User`. **Higher-kinded types (HKTs)** go one level further: they let you write a single function that works on *any container or wrapper shape* `F _` — whether `F` is `Option`, `Vec`, `Result _, E`, or a custom type of your own!

If you've never seen higher-kinded types before, don't let the name intimidate you. In this chapter, we'll build the intuition step by step with concrete examples:

1. **Type Constructors and Kinds** — understanding `F _` and `Result _, E`.
2. **`Functor`, `Bifunctor`, `Applicative`, and `Monad`** — mapping, lifting, and chaining across any wrapper.
3. **Flat Sequencing with `do` Notation** — writing clean, top-to-bottom monadic code with `<-`.
4. **`Foldable`, `RightFoldable`, and `Traversable`** — folding and effectfully traversing whole collections.
