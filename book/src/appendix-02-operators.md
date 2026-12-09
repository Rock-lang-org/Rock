# Appendix B: Standard Operators and Precedence

Rock parses infix operators according to their declared precedence (`0` through `255`; higher binds tighter). Function application has precedence **`8`**.

| Category | Operators | Backing Trait / Module |
| --- | --- | --- |
| Arithmetic | `+`, `-`, `*`, `/`, `%` | `std::num::arithmetic` |
| Unary | `-` (negation), `!` (logical/bitwise not), `*` (deref) | `std::ops::neg`, `std::ops::not`, `std::ops::deref` |
| Bitwise & shifts | `&`, `\|`, `^`, `<<`, `>>` | `std::ops::bitwise` |
| Comparison | `==`, `!=`, `<`, `<=`, `>`, `>=` | `std::cmp::eq`, `std::cmp::ord` |
| Logical | `&&`, `\|\|` | Short-circuiting boolean operators |
| Compound assignment | `+=`, `-=`, `*=`, `/=`, `%=`, `&=`, `\|=`, `^=`, `<<=`, `>>=` | `std::ops::assign` |
| Pipelines & I/O | `\|>` (pipe), `\|>>` (stream copy) | `std::functional::pipe`, `std::io::traits` |
| Functional / HKT | `<$>`, `<&>` (`Functor`), `<!>` (`Bifunctor`), `<*>` (`Applicative`), `>>-` (`Monad`), `<\|>` (fallback), `!>` (`ok_or`), `<&<` (`foldl`), `>&>` (`foldr`) | `std::functional::*`, `std::control::*` |
| Ranges & propagation | `..`, `..=`, `?` | `std::ops::range`, `Try` / `FromResidual` |
