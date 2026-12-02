# Generics

Generics let one declaration work for many concrete types while preserving static checking. A generic declaration is checked once, then specialized for the concrete types used by the program.

## Generic Data Types

Type parameters follow the declaration name. A generic struct can store a value of its parameter type, and a generic enum can carry one of several parameter types.

```rock
struct Wrapper T
    < value: T

enum Choice A, B
    First A
    Second B

main = !->
    number = Wrapper
        value: 7
    text: Choice I64, &Str = Choice::Second "rock"
    number.value.println!
    match text
        Choice::First value => value.println!
        Choice::Second value => value.println!
```

The concrete type of `number` is `Wrapper I64`, so `number.value` is `I64`. The concrete type of `text` is `Choice I64, &Str`, and its selected payload is `&Str`. The annotation on `text` is needed because `Second` provides no value from which to infer the `First` payload type. The output is `7` and `rock`.

Generic arguments are written with spaces and commas, not angle brackets: `Wrapper I64` and `Choice I64, &Str`.

## Default Type Arguments

A declaration can supply a fallback type for a parameter. Write each defaulted parameter in braces, after any required parameters. Defaults work on structs, enums, traits, and type aliases.

```rock
struct Pair A, {B = A}
    < first: A
    < second: B

type NumberPair {T = I64} = Pair T

enum Choice {T = I64}
    Empty
    Value T

main = !->
    numbers: NumberPair = Pair
        first: 7
        second: 9
    mixed: Pair I64, Bool = Pair
        first: 7
        second: true
    choice: Choice = Choice::Value 42
    %println numbers.second, "\n", mixed.second
    match choice
        Choice::Empty => 0.println!
        Choice::Value value => value.println!
```

`Pair I64` means `Pair I64, I64`: its omitted `B` uses the earlier argument `A`. `NumberPair` uses `T = I64`, and `Choice` uses its default payload type. Explicit arguments override defaults, so `mixed` stores a `Bool` in its second field. The output is `9`, `true`, and `42`.

Defaults are resolved in the declaration's module, not the caller's module. They may refer to earlier parameters, but not themselves or later parameters. A required parameter cannot follow a defaulted parameter, and the default must have the parameter's declared kind.

Value construction still uses inference first. A default does not force every instance to use that type:

```rock
struct Value {T = Bool}
    < value: T

main = !->
    number = Value
        value: 7
    flag: Value = Value
        value: true
    %println number.value, "\n", flag.value
```

The field establishes `Value I64` for `number`, despite the declaration's `Bool` default. In the annotation on `flag`, the omitted argument selects `Value Bool`. The output is `7` and `true` on separate lines. Construction uses a default only when inference leaves that argument unconstrained; types determined by a generic function's parameters remain generic.

Trait defaults can also use `Self`. The standard equality trait declares its right-hand parameter as `{Rhs = Self}`, so `T: PartialEq` means `T: PartialEq T`. An explicit `T: PartialEq U` still describes cross-type equality. Braces here declare defaults; they are not named arguments or associated-type constraints. Function type parameters remain inferred rather than gaining a new declaration syntax.

## Generic Functions

An unconstrained type parameter can be passed through a function without the function knowing its concrete representation.

```rock
identity: T -> T
identity = value -> value

main = !->
    number = identity 42
    flag = identity true
    %println number, "\n", flag
```

At the first call, inference chooses `T = I64`; at the second, it chooses `T = Bool`. The output is `42` and `true` on separate lines. The signature says that the result has exactly the same type as the argument.

Single uppercase ASCII letters (`T`, `A`, `N`, ...) introduce implicit generic parameters only in open declaration headers: function and method signatures (such as `identity: T -> T`) and `impl` headers (such as `impl Show for Wrapper T`). Everywhere else—struct and enum fields, type alias targets, trait header bounds, `impl` associated types, and function or method bodies—only type parameters declared by the enclosing item are in scope, and any undeclared single-letter type name reports an unknown-type error.

## Trait Bounds

A generic body may only use operations promised by its bounds. Put bounds in a `where` clause.

A bound can also name a concrete type on the left. `String: From T` means that the caller may choose any `T` that `String` knows how to convert:

```rock
print_as_string: T -> () where String: From T
print_as_string = value !->
    text: String = value.into!
    text.println!

main = !->
    print_as_string "hi"
    print_as_string 'c'
```

This prints `hi` and `c`. The result type of `.into!` is fixed by the `String` annotation, while the input type varies by call.

```rock
struct Box T
    < value: T

same_box: Box T -> Box T -> Bool where T: PartialEq
same_box = left, right -> left.value == right.value

main = !->
    left = Box
        value: 7
    left_again = Box
        value: 7
    equal = Box
        value: 7
    different = Box
        value: 9
    same_box left, equal .println!
    same_box left_again, different .println!
```

The body uses `==` between two values of type `T`, so it requires `T: PartialEq`, shorthand for `T: PartialEq T`. The trait argument names the right-hand operand type; `T: PartialEq U` instead permits comparing a `T` with a `U`. In both calls inference chooses `T = I64`; the output is `true` and `false`. Without the bound, the generic body would have no promise that `==` exists.

The same rule applies to named methods. Here `T: Show` supplies `show!`, and the concrete argument type must implement that capability.

```rock
show_value: &T -> String where T: Show
show_value = value -> value.show!

main = !->
    number = 42
    show_value &number .println!
```

Here `T` is inferred as `I64`; `I64` implements `Show`, and `show_value` returns a `String` containing `42`.

## Generic Implementations

An implementation can itself contain type parameters. This array implementation is selected only for arrays of length three, then its `T` is specialized from the receiver.

```rock
trait EchoArray
    @echo: I64 -> I64

impl EchoArray for [T; 3]
    @echo = value -> value

main = !->
    values = [7, 8, 9]
    values.echo 7 .println!
```

The receiver establishes `T = I64` and matches the required array length of three. The trait declares the argument and result of `echo` as `I64` independently of `T`; the method returns its argument, so the output is `7`. A generic implementation is not a promise that every possible instantiation works; its own bounds and receiver shape still have to match.

## Array-Length Parameters

An array's length can be a compile-time parameter. Declare it as `N: usize`
alongside ordinary type parameters; `usize` here describes a constant argument,
not an ordinary element type.

```rock
struct Buffer T, N: usize
    < data: [T; N]

impl Buffer T, N
    @len = -> N

filled: [I64; N] -> [I64; N]
filled = template -> [7; N]

main = !->
    buffer: Buffer I64, 3 = Buffer
        data: [10, 20, 30]
    buffer.len!.println!
    values = filled [1, 2]
    values[1].println!
```

This prints `3` and `7`. The function signature introduces `N` from its array
shape; each call specializes it to the argument's length. Data declarations
must declare length parameters explicitly. Length arguments also work in enums,
traits, and aliases. Repeated uses of `N` require equal lengths, including in
nested arrays. Repeat literals still require a copyable initializer.

These are array-length constants, not arbitrary compile-time computation: use
a nonnegative integer literal or an in-scope length parameter, not a runtime
variable or an arithmetic length expression.

## Type Aliases

An alias gives an existing type another spelling. It does not create a new nominal type or change ownership.

```rock
type Number = I64

identity: Number -> Number
identity = value -> value

main = !->
    identity 42 .println!
```

`Number` is an alias for `I64`, so `identity` accepts and returns `I64`. The output is `42`. Use a struct or enum when a distinct type is required.

## Associated Types

An associated type is chosen by each trait implementation. Callers can use `Self::Output` in a trait signature without repeating an output type as another generic parameter.

```rock
trait Projector
    type Output
    @project: Self::Output -> Self::Output

struct Identity

impl Projector for Identity
    type Output = I64
    @project = value -> value

main = !->
    identity = Identity
    identity.project 13 .println!
```

The implementation fixes `Identity::Output` to `I64`, so the argument and result of `project` are both `I64`. The output is `13`. An implementation must define every associated type required by its trait.

### Associated Types of a Generic Parameter

In an associated type definition or a function signature, `T::Name` names the associated type `Name` of a generic parameter `T`. The compiler looks for it in the traits that the `where` clause requires of `T`. This lets a blanket implementation forward another trait's associated type instead of inventing its own.

```rock
trait Measure
    type Unit
    @describe: Self::Unit

trait Report
    type Unit
    @report: Self::Unit

struct Distance
    < meters: I64

impl Measure for Distance
    type Unit = I64
    @describe = -> self.meters

impl Report for T where T: Measure
    type Unit = T::Unit
    @report = -> self.describe!

read: T -> T::Unit where T: Measure
read = value -> value.describe!

main = !->
    distance = Distance
        meters: 1500
    read distance .println!
```

`T::Unit` means "the `Unit` that `Measure` gives `T`". For `Distance` that is `I64`, so `report` returns `1500`, which the program prints. The standard library uses the same pattern for `TryInto`, whose `Error` is the `Error` of the matching `TryFrom` implementation.

The signature of `read` ties its return type to the `Measure` implementation for its argument, so callers get that implementation's `Unit` type. Exactly one bound on `T` must supply the associated type; if none does or multiple bounds supply it, the compiler reports an error.

## Constructor Parameters

Ordinary generics abstract over complete types such as `I64` or `Option I64`. Higher-kinded generics abstract over constructors such as `Option` or `Result _, I64`; the exact tested syntax is `F _` in a `where` bound. [Higher-Kinded Types](../functional/higher-kinded-types.md) begins with complete `Option`, `Result`, and `Vec` programs using that syntax. This chapter intentionally does not introduce a second spelling before those examples.

## Common Mistakes and Limits

Do not call a method or operator in a generic body without a bound that supplies it. Do not leave a `Result` error parameter implicit: write `Result I64, I64` or another concrete error type. Generic aliases and associated types preserve the underlying ownership rules; they do not make an owned value copyable or a borrowed value owned.
