# Matching Through References and Destructuring

When you match on or destructure a **reference** (`&T` or `&mut T`), Rock binds each inner payload or element **by reference** instead of moving it out of the owner:

- Matching `&Option String` binds `Some text` with `text: &String`.
- Destructuring `&mut (I64, I64)` binds `(left, right)` with `left: &mut I64` and `right: &mut I64`.

```rock
describe: &Option String -> ()
describe = maybe !->
    match maybe
        Some text => %println "present: ", text
        None => "absent".println!

main = !->
    name = Some (String::from "Rock")
    describe &name
    // `name` is still owned by `main` because `describe` only borrowed it
    describe &name
```

And here is destructuring a mutable reference to a tuple:

```rock
main = !->
    mut pair = (10, 20)
    (left, right) = &mut pair
    *left = *left + 5
    *right = *right + 5
    %println pair.0, ", ", pair.1
```

You can also mark an individual binding inside a pattern as `mut`:

```rock
main = !->
    (mut left, right) = (1, 2)
    left = left + right
    %println left, " ", right
```
