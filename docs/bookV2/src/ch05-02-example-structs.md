# An Example Program Using Structs

To see why structs make programs clearer, let's write a small program that calculates the area of a rectangle. We'll start with plain variables, then refactor with tuples, and finally refactor with a struct.

## Starting with Separate Variables

```rock
area: I64 -> I64 -> I64
area = width, height ->
    width * height

main = !->
    width1 = 30
    height1 = 50
    %println "The area of the rectangle is ", (area width1, height1), " square pixels."
```

This works, but `area` takes two anonymous `I64` parameters. Nothing in the signature tells you that those two numbers describe a single rectangle, and it's easy to accidentally pass `height` before `width`.

## Refactoring with Tuples

Grouping the dimensions into a tuple makes it clear they belong together:

```rock
area: (I64, I64) -> I64
area = dimensions ->
    dimensions.0 * dimensions.1

main = !->
    rect1 = (30, 50)
    %println "The area of the rectangle is ", (area rect1), " square pixels."
```

That's a little better — now `area` takes one argument — but `dimensions.0` and `dimensions.1` are cryptic. If we later draw the rectangle on screen, we'd have to remember which index is width and which is height.

## Refactoring with a Struct

Now let's give the data real names with a `Rectangle` struct:

```rock
struct Rectangle
    < width: I64
    < height: I64

area: &Rectangle -> I64
area = rectangle ->
    rectangle.width * rectangle.height

main = !->
    rect1 = Rectangle
        width: 30
        height: 50

    %println "The area of the rectangle is ", (area &rect1), " square pixels."
```

Look how much clearer this is:

1. `area` accepts `&Rectangle` — it **borrows** the rectangle so `main` keeps ownership of `rect1` and can continue using it afterward.
2. `rectangle.width * rectangle.height` reads like plain English.

Our `area` function is now clean and readable, but it is still a free function that happens to work on a `Rectangle`. In the next section, we'll attach `area` directly to `Rectangle` as a **method**.
