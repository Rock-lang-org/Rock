# Traits: Defining Shared Behavior

A **trait** defines a set of methods (and optionally associated types or constants) that a type must provide to offer a particular capability. Traits are Rock's way of expressing shared behavior across unrelated types — similar to interfaces in other languages, but checked at compile time with zero virtual-dispatch overhead by default.

## Declaring and Implementing a Trait

Suppose we have news articles and short posts, and we want both to produce a one-line summary:

```rock
trait Summary
    @summarize: String

struct Article
    headline: String
    author: String

impl Article
    new: &Str -> &Str -> Article
    new = headline, author -> Article
        headline: String::from headline
        author: String::from author

impl Summary for Article
    @summarize = -> %format self.headline, " by ", self.author

struct Post
    username: String
    content: String

impl Post
    new: &Str -> &Str -> Post
    new = username, content -> Post
        username: String::from username
        content: String::from content

impl Summary for Post
    @summarize = -> %format self.username, ": ", self.content

main = !->
    article = Article::new "Rock v0.8.1 Released", "Ada"
    post = Post::new "grace", "Traits keep abstractions clean!"

    article.summarize!.println!
    post.summarize!.println!
```

Every method inside a trait specifies its receiver contract (`@`, `^@`, or `~@`) just like inherent methods from [Chapter 5](ch05-00-structs.md).

## Default Method Implementations

A trait can provide a **default implementation** for a method. Implementing types inherit the default automatically, or can override it when they want custom behavior:

```rock
trait Summary
    @author: &Str
    @summarize: String
    @summarize = -> %format "(Read more from ", self.author!, "...)"

struct Note
    writer: String

impl Note
    new: &Str -> Note
    new = writer -> Note
        writer: String::from writer

impl Summary for Note
    @author = -> self.writer.as_str!

main = !->
    note = Note::new "Linus"
    note.summarize!.println!
```

## Associated Constants on Traits

Traits can also require or provide compile-time **associated constants**, accessed as `Type::NAME` or `T::NAME`:

```rock
trait Units
    const SYMBOL: &Str
    const SCALE: I64 = 1

struct Meters
    value: I64

impl Units for Meters
    const SYMBOL: &Str = "m"

struct Kilometers
    value: I64

impl Units for Kilometers
    const SYMBOL: &Str = "km"
    const SCALE: I64 = 1000

main = !->
    %println Meters::SYMBOL, " (scale ", Meters::SCALE, ")"
    %println Kilometers::SYMBOL, " (scale ", Kilometers::SCALE, ")"
```

## Disambiguating Inherent vs. Trait Calls

If a type has an inherent static function and a trait function with the same name:

- `Owner::name` calls the **inherent** function.
- `Owner::Trait::name` calls the **trait** member explicitly.

## The Orphan Rule

To prevent two independent libraries from defining conflicting implementations of the same trait for the same type, Rock enforces the **orphan rule**:

> You may implement a trait `Tr` for a type `T` only if **either** `Tr` is defined in your crate, **or** `T` (or a reference `&T` / `Box T` to it, or a trait type argument) is local to your crate.

In short, you can implement `Show` (from `std`) for your own `Article` struct, and you can implement your own `Summary` trait for `String` (from `std`), but you cannot implement `Show` for `Vec I64` inside your crate because both belong to `std`.
