# Basic types

In this guide we meet the types that belong to the language. We begin with a look at all of them, and then go through integers, floats, Booleans and strings.

## The types of the language

| Type | Examples | Holds |
|---|---|---|
| `Int` | `7`, `-2`, `1_000` | an integer |
| `Float` | `2.5`, `-0.1` | a number with a fraction |
| `Bool` | `True`, `False` | one of these two values |
| `String` | `"Ada"` | text |
| `Nil` | `Nil` | always the same value, when there is nothing to tell |
| `List(a)` | `[1, 2, 3]` | any number of values of one type |
| tuple | `#("Lima", 4)` | a fixed number of values, each with its own type |
| `Result(a, b)` | `Ok(7)`, `Error("empty")` | a success or a failure |

The last three hold other values, and each has a guide of its own: [lists](lists-and-recursion.md), [tuples](tuples-and-dictionaries.md) and [results](results-and-errors.md). There are two more types for binary data, which you will rarely need. They are in [Kernel](kernel.md#bitarray).

If you come from another language, you may miss two types:

- A *dictionary* finds a value by its key. It is not part of the language but of the module [aiv/dict](aiv-dict.md), and we use it in the guide on [tuples and dictionaries](tuples-and-dictionaries.md#dictionaries).
- Aiv has no *objects*. When you want to keep several values together under a name, you [declare a type with fields](declaring-types.md). For objects in JSON there is the module [aiv/json](aiv-json.md).

## Integers

An integer has the type `Int`. Let's try to print one:

```aiv
main!Print = print(7)
```

```output
T001 · Expected String and found Int. A template writes an Int, as in f"$n:d".
```

`print` takes a `String`, and `7` is an `Int`. The message also tells us what to do. A *template* is a string with an `f` in front, and `$total:d` inside it writes an integer:

```aiv
main!Print = print(f"The total is $total:d")
total = 2 + 3 * 4
```

```output
The total is 14
```

Multiplication goes before addition, as in school. Dividing two integers drops the fraction, and `%` gives what is left over:

```aiv
main!Print = print(f"$full:d full tables and $left:d more people")
full = 26 / 8
left = 26 % 8
```

```output
3 full tables and 2 more people
```

To save space, some examples list expressions instead of a whole program. In a block marked *All true*, each line has the value `True`:

```values
26 / 8 == 3
26 % 8 == 2
1_000_000 == 1000000
```

## Floats

A number with a point has the type `Float`. The operators for floats have a point too:

```values
2.5 +. 0.5 == 3.0
5.0 /. 2.0 == 2.5
```

Aiv does not mix `Int` and `Float`, and it does not convert one into the other for us:

```aiv
main!Print =
  2 * 1.5 == 3.0 -> print("yes")
  _ -> print("no")
```

```output
T001 · Expected Int and found Float.
```

Use `Int` for anything you count and for money in cents. A `Float` is not exact, as in most languages:

```values
0.1 +. 0.2 != 0.3
```

## Booleans

The type `Bool` has two values, `True` and `False`. Every condition is a `Bool`. Join conditions with `&&`, which means "and", or with `||`, which means "or". A `!` in front of a condition gives its opposite.

```aiv
main!Print = print(ticket(15) <> " and " <> ticket(40))
ticket age =
  age >= 4 && age < 18 -> "reduced"
  _ -> "regular"
```

```output
reduced and regular
```

The function `ticket` has two rows. The first one applies when its condition is `True`, and `_` covers every other case. [Another guide](decision-rows-and-case.md) explains these rows.

A value of another type never counts as true or false:

```aiv
main!Print = print("The hall is " <> sign(3))
sign seats =
  seats -> "open"
  _ -> "full"
```

```output
T001 · Expected Bool and found Int.
```

## Strings

A string goes between double quotes and has the type `String`. The operator `<>` joins two of them:

```aiv
main!Print = print("Row " <> "B" <> "\n" <> "Seat " <> "7")
```

```output
Row B
Seat 7
```

`\n` starts a new line. Write `\"` for a quote inside a string. A string can hold any character, such as `é` or `日`.

## Comparing values

`==` asks whether two values are equal, and `!=` whether they differ. They work with every type, also lists and tuples, as long as both sides have the same one:

```values
"ada" == "ada"
"Ada" != "ada"
7 == 3 + 4
True != False
[1, 2] == [1, 2]
#("Lima", 4) != #("Lima", 5)
```

`<`, `<=`, `>` and `>=` put integers in order, and `<.`, `<=.`, `>.` and `>=.` do the same with floats. There is no such operator for strings:

```aiv
main!Print =
  "Ada" < "Bo" -> print("Ada goes first")
  _ -> print("Bo goes first")
```

```output
T001 · Expected Int and found String.
```

The page on [Kernel](kernel.md) describes each of these types and every operator. In the next guide we put values to work in functions.
