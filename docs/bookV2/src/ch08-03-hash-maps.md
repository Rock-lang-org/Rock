# Storing Keys and Values with `HashMap K, V`

The third common collection is `HashMap K, V`, which maps keys of type `K` to values of type `V` using a fast SwissTable-style hash table. Instead of looking up elements by integer index like a `Vec`, you look them up by any key type that implements `Eq` and `Hash` — including integers, `String`, `&Str`, and tuples (up to 16 elements).

## Creating a Map and Inserting Entries

Create an empty map with `HashMap::new!` and add entries with `.insert`. Notice that `insert` returns `Option V`: `None` for a brand-new key, or `Some old_value` if that key was already present and replaced:

```rock
main = !->
    mut scores: HashMap String, I64 = HashMap::new!
    scores.insert (String::from "Blue"), 10
    scores.insert (String::from "Yellow"), 50

    replaced = scores.insert (String::from "Blue"), 25
    match replaced
        Some old => %println "Blue was ", old, ", now updated"
        None => "Blue was newly added".println!
```

## Accessing and Updating Values

Look up a value with `.get`, which takes a reference to the key (`&K`) and returns `Option &V`:

```rock
main = !->
    mut scores: HashMap String, I64 = HashMap::new!
    scores.insert (String::from "Blue"), 10

    team = String::from "Blue"
    match scores.get &team
        Some score => %println "Blue score: ", score
        None => "Team not found".println!
```

To mutate a stored value in place, use `.get_mut` (returning `Option &mut V`), or `.get_or_insert` / `.get_or_insert_with` to insert a default when the key is missing and immediately get a `&mut V` to update it:

```rock
main = !->
    mut counts: HashMap &Str, I64 = HashMap::new!
    words = ["rock", "is", "fast", "and", "rock", "is", "fun"]

    for word in words
        entry = counts.get_or_insert word, 0
        *entry = *entry + 1

    for (word, count) in counts.iter!
        %println *word, ": ", count
```

Look how clean that word-frequency counter is! `counts.get_or_insert word, 0` looks up `word`, inserts `0` if it isn't there yet, and returns a `&mut I64` that we increment with `*entry = *entry + 1`.

## Removing Entries

Use `.remove` to delete a key and get its owned value back (`Option V`), or `.remove_entry` to get back `Option (K, V)`:

```rock
main = !->
    mut scores: HashMap &Str, I64 = HashMap::new!
    scores.insert "Blue", 10
    scores.insert "Yellow", 50

    match scores.remove &"Yellow"
        Some value => %println "Removed Yellow with score ", value
        None => "Yellow not found".println!

    %println "Remaining entries: ", scores.len!
```

## Iterating, Cloning, and Printing

`HashMap` supports several convenient ways to inspect its contents (in unspecified hash order):

- `for (k, v) in map.iter!` (or `for (k, v) in &map`) borrows every `(key, value)` pair.
- `for k in map.keys!` borrows every key; `for v in map.values!` borrows every value.
- `for (k, v) in map` consumes the map and moves each `(key, value)` pair out.
- `map.clone!` duplicates the map when `K` and `V` are `Clone`, and `map.println!` formats it when `K` and `V` implement `Show`.

### Tuple Keys

Because tuples implement `Eq` and `Hash`, you can use composite keys like grid coordinates without writing a custom struct:

```rock
main = !->
    mut grid: HashMap (I64, I64), &Str = HashMap::new!
    grid.insert (0, 0), "origin"
    grid.insert (1, 2), "treasure"

    pos = (1, 2)
    match grid.get &pos
        Some label => (*label).println!
        None => "empty".println!
```

### Custom Key Types (`Hash` and `Eq`)

Any type can be used as a `HashMap` key as long as it implements `Eq` (and `PartialEq`) plus `Hash` (`@hash: I64`). The only invariant is that two equal keys must always return the same hash. Here is how to use a custom `Team` enum as a map key:

```rock
enum Team
    Red
    Blue
    Green

impl Team
    @id: I64
    @id = ->
        match *self
            Team::Red => 0
            Team::Blue => 1
            Team::Green => 2

impl PartialEq Team for Team
    @== = other -> self.id! == other.id!

impl Eq for Team

impl Hash for Team
    @hash = -> self.id!

main = !->
    mut scores: HashMap Team, I64 = HashMap::new!
    scores.insert Team::Red, 15
    scores.insert Team::Blue, 42

    key = Team::Blue
    match scores.get &key
        Some score => %println "Blue score: ", score
        None => "not found".println!
```

## Summary

Vectors, strings, and hash maps cover the vast majority of everyday data-storage needs in Rock, all with full compile-time ownership tracking.

In the next chapter, we'll look at how Rock handles operations that can fail — **Error Handling** with `Result` and `?`!
