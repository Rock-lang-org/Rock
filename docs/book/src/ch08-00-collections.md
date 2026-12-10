# Common Collections

Rock's standard library includes several versatile data structures called **collections**. Unlike built-in arrays and tuples (which live on the stack and have fixed sizes), collections store their data on the **heap**, meaning their size can grow or shrink dynamically at runtime.

In this chapter, we'll explore the three collections you will use most often in everyday Rock programs:

1. **`Vec T`** — a growable list of values stored contiguously in memory.
2. **`String`** — an owned, growable UTF-8 text buffer.
3. **`HashMap K, V`** — a fast key-value dictionary backed by a SwissTable hash table.

All three types are included in the standard prelude, so you can use them without any imports.
