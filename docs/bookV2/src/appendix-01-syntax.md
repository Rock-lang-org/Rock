# Appendix A: Syntax and Keywords Quick Reference

## Core Syntax Forms

| Construct | Syntax | Chapter |
| --- | --- | --- |
| Binding / annotated binding | `x = 42` / `x: I64 = 42` | Ch. 3.1 |
| Mutable binding | `mut x = 42` | Ch. 3.1 |
| Compile-time constant | `const MAX: I64 = 100` | Ch. 3.1 |
| Function & signature | `add: I64 -> I64 -> I64` / `add = a, b -> a + b` | Ch. 3.3 |
| Unit-returning function | `main = !-> ...` | Ch. 3.3 |
| Curried function | `add = a, b ~> a + b` | Ch. 12.2 |
| Zero-arg call | `foo!` / `x.len!` | Ch. 3.3 |
| References & deref | `&x`, `&mut x`, `*r`, `&^*r` | Ch. 4.2 |
| Slices | `&s[..5]`, `&arr[1..4]`, `&mut arr[..]` | Ch. 4.3 |
| Struct & `impl` | `struct S` / `impl S` | Ch. 5 |
| Method receivers | `@m` (`&Self`), `^@m` (`&mut Self`), `~@m` (`Self`) | Ch. 5.3 |
| Enum & `match` | `enum E` / `match x` / `Pat => expr` | Ch. 6 |
| Module / import / export | `mod foo` / `> foo::bar` / `< bar` | Ch. 7 |
| Conditional compilation | `cfg(target_os = "linux")` | Ch. 7.3 |
| Generics & defaults | `struct Pair A, {B = A}` / `N: usize` | Ch. 10.1 |
| Traits & bounds | `trait T` / `impl T for S` / `where A: T` | Ch. 10.2–3 |
| Call holes & sections | `f _, 10`, `(+ 1)`, `(.len!)`, `(!.println!)` | Ch. 12.2 |
| Higher-kinded bounds | `where F _: Functor` / `Result _, E` | Ch. 15.1 |
| `do` notation | `do` / `x <- action` / `pure x` | Ch. 15.3 |
| Custom operator | `infix 9 %%` | Ch. 17.1 |
| Declarative macro | `macro m` / `%m ...` / `$( ... )*` | Ch. 17.2 |
| Unsafe & FFI | `unsafe ...` / `*T` / `extern "sym" name: ...` | Ch. 17.3–4 |

## Keywords

`as`, `break`, `cfg`, `const`, `continue`, `do`, `else`, `enum`, `extern`, `false`, `for`, `if`, `impl`, `in`, `infix`, `loop`, `macro`, `match`, `mod`, `mut`, `return`, `self`, `Self`, `struct`, `then`, `trait`, `true`, `type`, `unsafe`, `where`, `while`.
