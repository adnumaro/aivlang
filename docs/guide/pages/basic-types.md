# Basic types

In this guide we look at the simplest values of Aiv: numbers, `True` and `False`, and texts. We also see how to compare them.

## Whole numbers

A whole number has the type `Int`. Let's try to print one:

```aiv
main!Print = print(7)
```

```output
T001 · Expected String and found Int. A template writes an Int, as in f"$n:d".
```

`print` takes a text, and `7` is not one. The message also tells us what to do. A *template* is a text with an `f` in front, and `$total:d` inside it writes a whole number:

```aiv
main!Print = print(f"The total is $total:d")
total = 2 + 3 * 4
```

```output
The total is 14
```

Multiplication goes before addition, as in school. Division between whole numbers drops the fraction, and `%` gives what is left over:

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

## Numbers with a fraction

A number with a point has the type `Float`. Its operators have a point too:

```values
2.5 +. 0.5 == 3.0
5.0 /. 2.0 == 2.5
```

Aiv does not mix the two kinds of number, and it does not convert one into the other for us:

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

## True and False

A condition has the type `Bool`, and its value is `True` or `False`. Join conditions with `&&`, which means "and", or with `||`, which means "or". A `!` in front of a condition turns it into its opposite.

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

Only a `Bool` can be a condition. A number or a text never counts as true:

```aiv
main!Print = print("The hall is " <> sign(3))
sign seats =
  seats -> "open"
  _ -> "full"
```

```output
T001 · Expected Bool and found Int.
```

## Text

A text goes between double quotes and has the type `String`. The operator `<>` joins two of them:

```aiv
main!Print = print("Row " <> "B" <> "\n" <> "Seat " <> "7")
```

```output
Row B
Seat 7
```

`\n` starts a new line. Write `\"` for a quote inside a text. Texts can hold any character, such as `é` or `日`.

## Comparing values

`==` asks whether two values are equal, and `!=` whether they differ. They work with values of any type, as long as both sides have the same one:

```values
"ada" == "ada"
"Ada" != "ada"
7 == 3 + 4
True != False
```

`<`, `<=`, `>` and `>=` put whole numbers in order. There is no such operator for texts:

```aiv
main!Print =
  "Ada" < "Bo" -> print("Ada goes first")
  _ -> print("Bo goes first")
```

```output
T001 · Expected Int and found String.
```

The page on [Kernel](kernel.md) lists every type and operator that Aiv has without an import. In the next guide we put values to work in functions.
