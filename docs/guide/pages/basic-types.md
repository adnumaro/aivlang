# Basic types

In this guide we learn about the basic types of Aiv: integers, floats, Booleans, strings and `Nil`. Other types, such as lists and tuples, come in [the next guide](lists-and-tuples.md).

Each line shows a value and its type:

```types
7               Int
0x1f            Int
2.5             Float
True            Bool
"Ada"           String
Nil             Nil
[1, 2, 3]       List(Int)
#("Lima", 4)    #(String, Int)
```

## Basic arithmetic

An integer has the type `Int`. Let's try to print one:

```aiv
main!Print = print(7)
```

```output
7
```

```built
main!Print = print("7")
```

`print` takes a `String`, and `7` is an `Int`. No digit gets lost if we write it as a string, so the Kit does that for us. The second program is what `aivk build` leaves in the file.

To put an integer into a longer text, use a *template*. That is a string with an `f` in front, and `$total:d` inside it writes the integer:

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

A number with a point has the type `Float`. The operators for floats have a point too:

```values
2.5 +. 0.5 == 3.0
5.0 /. 2.0 == 2.5
```

Aiv does not mix `Int` and `Float`. If we write an integer beside a float, the Kit makes it a float, and the operator gets its point:

```aiv
main!Print =
  2 * 1.5 == 3.0 -> print("yes")
  _ -> print("no")
```

```output
yes
```

```built
main!Print =
  2.0 *. 1.5 == 3.0 -> print("yes")
  _ -> print("no")
```

That works only for a number written in the program. The Kit does not turn a computed `Int` into a `Float`:

```aiv
main!Print =
  seats * 1.5 == 4.5 -> print("yes")
  _ -> print("no")
seats = 2 + 1
```

```output
T001 · * takes two Int values, and *. two Float values.
  With that corrected, this row still has T001:
    Expected Float and found Int. Only a number in the source becomes a Float.
```

A float never becomes an integer by itself, because its fraction could get lost. It never becomes a string by itself either.

Use `Int` for anything you count and for money in cents. A `Float` is not exact, as in most languages:

```values
0.1 +. 0.2 != 0.3
```

## Booleans and Nil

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

`Nil` is a type with a single value, which is also written `Nil`. It says that there is nothing to report, as when a search finds nothing. It is not a condition, and a value of another type is never `Nil`. We use it in the guide on [results and errors](results-and-errors.md).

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

`==` asks whether two values are equal, and `!=` whether they differ. They work with every type, as long as both sides have the same one:

```values
"ada" == "ada"
"Ada" != "ada"
7 == 3 + 4
True != False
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

The page on [Kernel](kernel.md) describes each of these types and every operator. Next we look at two types that hold other values.
