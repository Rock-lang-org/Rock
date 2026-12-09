# Smart Pointers and Resource Management

In [Chapter 4](ch04-00-understanding-ownership.md), we learned about ordinary references (`&T` and `&mut T`), which borrow data without owning it. **Smart pointers**, on the other hand, are data structures that act like pointers *and* carry additional metadata and ownership guarantees — most commonly, owning the data they point to and freeing it automatically when dropped.

You have already used two smart pointers without realizing it: `String` and `Vec T` both own heap memory and clean it up on drop. In this chapter, we'll explore the core smart pointers and resource-management traits in Rock's standard library:

1. **`Box T`** — allocating a value on the heap and enabling recursive types.
2. **`Deref`** — letting a smart pointer be dereferenced with `*` like a regular reference.
3. **`Drop`** — running custom cleanup code deterministically when a value leaves scope.
4. **`Arc T`** — sharing immutable ownership safely across multiple owners and threads.
