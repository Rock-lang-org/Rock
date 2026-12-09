# Storing UTF-8 Text with `String`

We introduced `String` (owned, growable text) and `&Str` (borrowed string slices) in [Chapter 4](ch04-00-understanding-ownership.md). Now let's look at how to manipulate, inspect, search, and parse UTF-8 text in practice.

## Creating and Appending to a `String`

You can build a `String` from a literal with `String::from`, start empty with `String::new!`, append with `push_str`, or concatenate with `+`:

```rock
main = !->
    mut message = String::from "Hello"
    message.push_str ", "
    message.push_str "Rock!"
    message.println!

    combined = "Good " + "morning"
    combined.println!
```

You can also assemble formatted text from mixed types using `%format`:

```rock
main = !->
    user = "Ada"
    score = 98
    summary = %format user, " scored ", score, " points"
    summary.println!
```

## UTF-8: Bytes vs. Unicode Scalars

Every `String` and `&Str` in Rock is guaranteed to be valid **UTF-8**. In UTF-8, ASCII characters take 1 byte, while accented letters, Greek letters, and emoji take 2 to 4 bytes.

Because of that:

- `.len!` returns the length in **bytes**.
- `.char_count!` returns the number of **Unicode scalar values** (`Char`).
- `.chars!` lets you traverse each `Char` in order.

```rock
main = !->
    text = "café"
    %println "bytes: ", text.len!, ", chars: ", text.char_count!
```

`"café"` is 5 bytes long (`é` takes 2 bytes in UTF-8), even though it has 4 characters. When you slice a string with `&text[start..end]`, Rock verifies that both byte offsets land on valid UTF-8 character boundaries.

## Everyday UTF-8 String Methods

Rather than working with raw bytes, reach for Rock's UTF-8-aware string methods on both `&Str` and `String` for searching, splitting, trimming, and editing text:

```rock
main = !->
    raw = "  hello, rock!  "
    clean = raw.trim!

    %println "trimmed: '", clean, "'"
    %println "contains 'rock': ", clean.contains "rock"
    %println "starts with 'hello': ", clean.starts_with "hello"
    %println "upper: ", clean.to_uppercase!
    %println "replaced: ", clean.replace "rock", "world"

    for word in "one   two\tthree".split_whitespace!
        %println "word: ", word

    match "key=value".split_once "="
        Some (k, v) => %println k, " -> ", v
        None => "no separator".println!
```

### Parsing Text into Numbers

To parse a string into an `I64`, call `.parse_i64!` (which returns `Option I64`, as we saw in [Chapter 2](ch02-00-guessing-game.md)):

```rock
main = !->
    match "42".parse_i64!
        Some n => %println "parsed: ", n * 2
        None => "not a number".println!
```

If you need to know *why* parsing failed (`Empty`, `InvalidDigit`, or `Overflow`), use `std::num::parse::parse_i64` or `TryFrom` (covered in [Chapter 9](ch09-01-result-and-domain-errors.md)).

### Validating Incoming UTF-8

At I/O boundaries (such as reading a socket or file buffer), `String::from_utf8` validates that a `&[U8]` slice is legal UTF-8 and returns `Option String` before you hand it to the rest of your program.
