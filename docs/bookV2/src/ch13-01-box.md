# Using `Box T` to Point to Data on the Heap

The simplest smart pointer is `Box T` (in the prelude). A `Box` stores a single value of type `T` on the heap while keeping only a small fixed-size pointer on the stack.

```rock
main = !->
    boxed = Box::new 42
    %println "boxed = ", *boxed
```

`Box::new 42` allocates space for an `I64` on the heap and moves `42` into it. When `boxed` goes out of scope at the end of `main`, both the pointer on the stack and the heap allocation are freed automatically.

## Enabling Recursive Types

The most common reason to use `Box T` is defining a **recursive type** — a type whose definition contains another value of the same type.

At compile time, Rock needs to know how many bytes every type occupies. If a linked list enum held `List` directly inside itself, its size would be infinite! Wrapping the recursive payload in `Box List` breaks the cycle because a `Box` always has the fixed size of a single pointer:

```rock
enum List
    Cons I64, Box List
    Nil

sum_list: &List -> I64
sum_list = list ->
    match list
        List::Nil => 0
        List::Cons head, tail => head + sum_list &(*(*tail))

main = !->
    list = List::Cons 1, (Box::new (List::Cons 2, (Box::new (List::Cons 3, (Box::new List::Nil)))))
    %println "sum = ", sum_list &list
```

## Querying a Value's Size

The standard library provides `sizeof` (in the prelude) to inspect the stack size in bytes of any value:

```rock
main = !->
    a: I64 = 0
    b = Box::new ([0; 64])
    %println "I64 bytes: ", sizeof &a
    %println "Box bytes: ", sizeof &b
```

Even though the array inside `b` is 512 bytes on the heap, `b` itself is just one pointer on the stack!
