# Comments

All programmers strive to make their code easy to understand, but sometimes an extra explanation helps the next person reading it (including your future self). In those cases, you can leave *comments* in your source code that the compiler completely ignores.

Rock supports two comment styles:

1. **Line comments** start with `//` and continue until the end of the line.
2. **Block comments** start with `/*` and end with `*/`, and can span multiple lines.

```rock
// A simple greeting program
main = !->
    // Print a friendly message
    "Hello, Rock!".println!

    /*
       Block comments are handy when you want to write
       a longer note across several lines.
    */
    lucky = 7 // Comments can also appear at the end of a line
    %println "Lucky number: ", lucky
```

For multi-line explanations, most Rock code uses consecutive `//` lines above the code being described.
