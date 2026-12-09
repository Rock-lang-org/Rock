# Appendix A: Syntax and Keywords Quick Reference

## Core Syntax Forms

| Construct | Syntax | Chapter |
| --- | --- | --- |
| Binding / annotated binding | `x = 42` / `x: I64 = 42` | [Ch. 3.1](ch03-01-bindings-and-mutability.md) |
| Mutable binding | `mut x = 42` | [Ch. 3.1](ch03-01-bindings-and-mutability.md) |
| Compile-time constant | `const MAX: I64 = 100` | [Ch. 3.1](ch03-01-bindings-and-mutability.md) |
| Function & signature | `add: I64 -> I64 -> I64` / `add = a, b -> a + b` | [Ch. 3.3](ch03-03-functions.md) |
| Unit-returning function | `main = !-> ...` | [Ch. 3.3](ch03-03-functions.md) |
| Curried function | `add = a, b ~> a + b` | [Ch. 12.2](ch12-02-partial-application.md) |
| Zero-arg call | `foo!` / `x.len!` | [Ch. 3.3](ch03-03-functions.md) |
| References & deref | `&x`, `&mut x`, `*r`, `&^*r` | [Ch. 4.2](ch04-02-references-and-borrowing.md) |
| Slices | `&s[..5]`, `&arr[1..4]`, `&mut arr[..]` | [Ch. 4.3](ch04-03-slices.md) |
| Struct & `impl` | `struct S` / `impl S` | [Ch. 5](ch05-00-structs.md) |
| Method receivers | `@m` (`&Self`), `^@m` (`&mut Self`), `~@m` (`Self`) | [Ch. 5.3](ch05-03-method-syntax.md) |
| Enum & `match` | `enum E` / `match x` / `Pat => expr` | [Ch. 6](ch06-00-enums.md) |
| Module / import / export | `mod foo` / `> foo::bar` / `< bar` | [Ch. 7](ch07-00-packages-and-modules.md) |
| Conditional compilation | `cfg(target_os = "linux")` | [Ch. 7.3](ch07-03-imports-cfg-and-lints.md) |
| Generics & defaults | `struct Pair A, {B = A}` / `N: usize` | [Ch. 10.1](ch10-01-generic-types.md) |
| Traits & bounds | `trait T` / `impl T for S` / `where A: T` | Ch. 10.2–3 |
| Call holes & sections | `f _, 10`, `(+ 1)`, `(.len!)`, `(!.println!)` | [Ch. 12.2](ch12-02-partial-application.md) |
| Higher-kinded bounds | `where F _: Functor` / `Result _, E` | [Ch. 15.1](ch15-01-type-constructors.md) |
| `do` notation | `do` / `x <- action` / `pure x` | [Ch. 15.3](ch15-03-do-notation.md) |
| Custom operator | `infix 9 %%` | [Ch. 17.1](ch17-01-custom-operators.md) |
| Declarative macro | `macro m` / `%m ...` / `$( ... )*` | [Ch. 17.2](ch17-02-macros.md) |
| Unsafe & FFI | `unsafe ...` / `*T` / `extern "sym" name: ...` | Ch. 17.3–4 |

## Keywords

`as`, `break`, `cfg`, `const`, `continue`, `do`, `else`, `enum`, `extern`, `false`, `for`, `if`, `impl`, `in`, `infix`, `loop`, `macro`, `match`, `mod`, `mut`, `return`, `self`, `Self`, `struct`, `then`, `trait`, `true`, `type`, `unsafe`, `where`, `while`.
