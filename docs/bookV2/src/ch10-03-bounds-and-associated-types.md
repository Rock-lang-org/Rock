# Trait Bounds and Associated Types

Generic functions become truly useful when you combine them with traits: instead of accepting *any* type `T`, you constrain `T` to types that implement the capabilities your function actually needs.

## Constraining Generics with `where`

Attach trait bounds with a `where` clause on a function signature or `impl` block:

```rock
trait Summary
    @summarize: String

notify: &T -> () where T: Summary
notify = item !->
    %println "Breaking news! ", item.summarize!

struct Alert
    text: String

impl Alert
    new: &Str -> Alert
    new = text -> Alert
        text: String::from text

impl Summary for Alert
    @summarize = -> self.text.clone!

main = !->
    alert = Alert::new "Tests passed"
    notify &alert
```

You can require multiple bounds by separating them with commas:

```rock
announce: &T -> () where T: Show, T: Clone
announce = item !->
    copy = item.clone!
    %println "Item: ", copy

main = !->
    name = String::from "Rock"
    announce &name
```

Rock also allows `where` clauses to constrain **concrete types** — for example, `where String: From T`, which says "`String` must know how to be constructed from `T`":

```rock
label: T -> String where String: From T
label = value ->
    %format "[", (String::from value), "]"

main = !->
    (label 42).println!
    (label "ok").println!
```

## Generic `impl` Blocks

You can implement methods or traits conditionally — only for types that satisfy specific bounds:

```rock
struct Wrapper T
    value: T

impl Wrapper T
    new: T -> Wrapper T
    new = value -> Wrapper
        value: value

impl Wrapper T where T: Show
    @print_wrapped: ()
    @print_wrapped = !->
        %println "<", self.value, ">"

main = !->
    w = Wrapper::new 99
    w.print_wrapped!
```

A `Wrapper` holding a type that implements `Show` gets `.print_wrapped!`; a `Wrapper` holding a type without `Show` still works as a `Wrapper`, it just doesn't expose `.print_wrapped!`.

## Associated Types

Sometimes a trait has a natural "output" or "element" type that is uniquely determined by the implementing type. Rather than forcing every caller to specify an extra generic parameter, declare an **associated type** inside the trait with `type Name`:

```rock
trait Container
    type Item
    @first: Option &Self::Item

struct BoxedInt
    value: I64

impl BoxedInt
    new: I64 -> BoxedInt
    new = value -> BoxedInt
        value: value

impl Container for BoxedInt
    type Item = I64
    @first = -> Some &self.value

inspect_first: &C -> Option &C::Item where C: Container
inspect_first = container ->
    container.first!

main = !->
    b = BoxedInt::new 42
    match inspect_first &b
        Some n => %println "first = ", n
        None => "empty".println!
```

Notice how `C::Item` can be used directly in function signatures and `impl` headers whenever a `where` bound provides `Container`. You have already encountered associated types in the standard library: `TryFrom` defines `type Error` so each conversion chooses its own error type!

## Summary

Generics, traits, `where` bounds, associated constants, and associated types let you write reusable, type-safe abstractions that compile down to fast, specialized code.

Now let's put everything from Chapters 1 through 10 together in a real hands-on project: building a command-line file-search tool in **[Chapter 11](ch11-00-io-project.md)**!
