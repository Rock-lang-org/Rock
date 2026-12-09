# Understanding Ownership

*Ownership* is Rock's most distinctive feature, and it has deep implications for the rest of the language. It enables Rock to manage memory safely and deterministically **without needing a garbage collector** and without asking you to manually free allocations.

Because ownership is a new concept for many programmers, it takes a little time to get used to. The good news is that once it clicks, it becomes second nature — and every chapter from here on (structs, enums, collections, closures, and concurrency) will make much more sense.

In this chapter, we'll cover ownership in three parts:

1. **What Is Ownership?** — moves, copies, clones, and automatic cleanup.
2. **References and Borrowing** — letting code use a value without taking ownership of it.
3. **The Slice Type** — borrowing a contiguous portion of a string or array.
