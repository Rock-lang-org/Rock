# Method Syntax and Receiver Contracts

*Methods* are functions defined within the context of a struct (or enum, or trait) inside an `impl` (implementation) block. Their first implicit argument is `self`, representing the instance the method is called on.

## Defining a Method

Let's turn `area` from the previous section into a method on `Rectangle`:

```rock
struct Rectangle
    width: I64
    height: I64

impl Rectangle
    new: I64 -> I64 -> Rectangle
    new = width, height -> Rectangle
        width: width
        height: height

    @area: I64
    @area = -> self.width * self.height

main = !->
    rect1 = Rectangle::new 30, 50

    %println "The area of the rectangle is ", rect1.area!, " square pixels."
```

Notice that `Rectangle`'s fields no longer need `<`: keeping fields private and providing a `Rectangle::new` constructor inside `impl` is the idiomatic Rock default! Now look at `@area`:

- It lives inside `impl Rectangle`, so Rock knows it belongs to `Rectangle`.
- The `@` prefix tells Rock that `area` **borrows** its receiver (`self`) with a shared reference (`&Rectangle`).
- Because `area` takes no extra arguments besides `self`, we call it with `rect1.area!`.

## Receiver Contracts: `@`, `^@`, and `~@`

Every method in Rock declares its ownership contract right on its name using one of three **receiver markers**:

| Marker | Receiver type | What it means | Caller requirement |
| --- | --- | --- | --- |
| `@name` | `&Self` | **Shared borrow** — reads the instance without modifying or consuming it | Any binding (immutable or `mut`) |
| `^@name` | `&mut Self` | **Mutable borrow** — modifies the instance in place | Binding must be `mut` |
| `~@name` | `Self` | **Consuming move** — takes ownership of the instance; caller cannot use it afterward | Owned binding |

Here is a single `Counter` struct demonstrating all three contracts side by side:

```rock
struct Counter
    value: I64

impl Counter
    new: I64 -> Counter
    new = value -> Counter
        value: value

    @read: I64
    @read = -> self.value

    ^@add: I64 -> ()
    ^@add = amount !->
        self.value = self.value + amount

    ~@into_value: I64
    ~@into_value = -> self.value

main = !->
    mut counter = Counter::new 10

    %println "initial: ", counter.read!
    counter.add 5
    %println "after add: ", counter.read!

    final_value = counter.into_value!
    %println "final: ", final_value
    // `counter` was moved by `into_value!` and can no longer be used here
```

Notice how readable the API is at a glance: just by looking at `@`, `^@`, or `~@`, you immediately know whether a method inspects, mutates, or consumes the value.

### Field vs. Method Shorthand

Inside a method body, you access fields through `self.field` (or `@field` as a concise shorthand). If a struct has a field and a method with the **same name** (for example, a `size` field and a `@size` method), Rock disambiguates them cleanly:

- `self.size` reads the **field**.
- `self.size!` calls the zero-argument **method**.

## Methods with More Parameters

Methods can take additional parameters after `=`, just like ordinary functions:

```rock
struct Rectangle
    width: I64
    height: I64

impl Rectangle
    new: I64 -> I64 -> Rectangle
    new = width, height -> Rectangle
        width: width
        height: height

    @area: I64
    @area = -> self.width * self.height

    @can_hold: &Rectangle -> Bool
    @can_hold = other ->
        self.width > other.width && self.height > other.height

main = !->
    rect1 = Rectangle::new 30, 50
    rect2 = Rectangle::new 10, 40
    rect3 = Rectangle::new 60, 45

    %println "Can rect1 hold rect2? ", (rect1.can_hold &rect2)
    %println "Can rect1 hold rect3? ", (rect1.can_hold &rect3)
```

## Associated Functions

Functions inside an `impl` block that do **not** have a receiver marker (`@`, `^@`, or `~@`) are called *associated functions*. They are associated with the type itself rather than a specific instance, and are commonly used as constructors like `String::from` or `Rectangle::square`:

```rock
struct Rectangle
    width: I64
    height: I64

impl Rectangle
    square: I64 -> Rectangle
    square = size ->
        Rectangle
            width: size
            height: size

    @area: I64
    @area = -> self.width * self.height

main = !->
    sq = Rectangle::square 12
    %println "Square area: ", sq.area!
```

Call an associated function using the `::` path separator: `Rectangle::square 12`.

## Summary

Structs let you create meaningful custom types tailored to your domain, and `impl` blocks keep a type's behavior right next to its data with explicit `@`, `^@`, and `~@` ownership contracts.

Structs are great when a value has *all* of a fixed set of fields. Next, we'll look at **enums**, which let you represent a value that can be *one of several* possible variants!
