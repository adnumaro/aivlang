# Kernel

The types, values, operators and functions that every Aiv module has without an import.

Aiv has no module called `kernel`. This page lists what belongs to the language itself. You always write these names without a module name. The syntax around it, such as `case` and decision rows, has its own page, [Kernel forms](kernel-forms.md).

The functions `print` and `trace` are not here. You also write them without a module name, but a module needs permission to use them. They belong to [aiv/console](aiv-console.md) and [aiv/observe](aiv-observe.md).

Examples come in two kinds. A complete program has its output under it. In a block marked *All true*, each line is an expression with the value `True`.

## Summary

| Types | Description |
|---|---|
| [`Int`](#int) | Integers of any size |
| [`Float`](#float) | Numbers with a fractional part |
| [`Bool`](#bool) | `True` or `False` |
| [`String`](#string) | Text |
| [`Nil`](#nil) | The type with a single value, `Nil` |
| [`List(a)`](#list-a) | Any number of elements of one type |
| [`#(a, b)`](#tuple) | A tuple, with a fixed number of elements |
| [`Result(a, b)`](#result-a-b) | A success or a failure |
| [`BitArray`](#bitarray) | Raw binary data |
| [`UtfCodepoint`](#utfcodepoint) | One Unicode code point |

| Operators | Description |
|---|---|
| [`+` `-` `*` `/` `%`](#arithmetic-with-int) | Arithmetic with `Int` |
| [`+.` `-.` `*.` `/.`](#arithmetic-with-float) | Arithmetic with `Float` |
| [`==` `!=`](#equality) | Equality of two values of the same type |
| [`<` `<=` `>` `>=`](#order) | Order of two `Int` values |
| [`<.` `<=.` `>.` `>=.`](#order) | Order of two `Float` values |
| [`&&` `||` `!`](#logic) | Logic with `Bool` |
| [`<>`](#joining-strings) | Joins two `String` values |

| Functions | Description |
|---|---|
| [`map`](#map) | Calls a function for each element of a list and gives the results |
| [`filter`](#filter) | Keeps the elements for which a function gives `True` |
| [`all`](#all) | Whether a function gives `True` for every element |
| [`any`](#any) | Whether a function gives `True` for at least one element |
| [`find`](#find) | The first element for which a function gives `True` |
| [`fold`](#fold) | Carries a result through a list |

## Types

### Int

Integers, positive or negative. They have no maximum size on Erlang. The values `0` and `-0` are the same integer, also in a list.

An underscore can separate digits. The prefixes `0x`, `0o` and `0b` write a number in base 16, 8 and 2.

```values
1_000 == 1000
0xff == 255
0b101 == 5
2 * 9_999_999_999_999_999_999 == 19_999_999_999_999_999_998
```

### Float

Numbers with a fractional part. The point is required, so `2` is an `Int` and `2.0` is a `Float`.

Where a program needs a `Float`, an integer written in the source becomes one if a `Float` can hold it exactly. The Kit also adds the point to the operator:

```aiv
main!Print =
  2 + 1.5 == 3.5 -> print("yes")
  _ -> print("no")
```

```output
yes
```

```built
main!Print =
  2.0 +. 1.5 == 3.5 -> print("yes")
  _ -> print("no")
```

An `Int` that the program computes never becomes a `Float`, and a `Float` never becomes an `Int`:

```aiv
main!Print =
  twice(1.5) == 3.0 -> print("yes")
  _ -> print("no")
twice n = n * 2
```

```output
T001 · Expected Int and found Float.
```

Like floats in other languages, they are not exact:

```values
0.1 +. 0.2 != 0.3
```

### Bool

`True` or `False`, with a capital letter. Comparisons return a `Bool`, and the conditions of a function need one. Other types never count as true or false:

```aiv
main!Print =
  1 && True -> print("yes")
  _ -> print("no")
```

```output
T001 · Expected Bool and found Int.
```

### String

Text between double quotes. Write `\"` for a quote, `\n` for a new line and `\u{41}` for a code point by its number.

```values
"\u{41}iv" == "Aiv"
```

An `f` before the quotes makes a template. `$name` inserts a `String` and `$name:d` inserts an `Int`:

```aiv
main!Print = "Ada",3 |> label print
label name seats = f"$name has $seats:d seats"
```

```output
Ada has 3 seats
```

Where a program needs a `String` and has a number or a name that holds an `Int`, the Kit writes a string. The number gets quotes, and the name goes into a template:

```aiv
main!Print = print(seats)
seats = 2 + 1
```

```output
3
```

```built
main!Print = print(f"$seats:d")
seats = 2 + 1
```

A template takes names only. So the Kit writes a longer value, such as a field or a calculation, only where it can stand at the start of a [chain](chains.md):

```aiv
Seat(name String, row Int)
main!Print = print(ada.row)
ada = Seat(name: "Ada", row: 4)
```

```output
4
```

```built
Seat(name String, row Int)
main!Print = ada.row |> f"$0:d" print
ada = Seat(name: "Ada", row: 4)
```

Anywhere else it is refused, also in `html.text(seat.row)` inside a list. Give the value a name first:

```aiv
Seat(name String, row Int)
main!Print = Seat(name: "Ada", row: 4) |> label print
label seat = seat.name <> " in row " <> seat.row
```

```output
T001 · Expected String and found Int. A template writes an Int, as in f"$n:d".
```

```aiv
Seat(name String, row Int)
main!Print = Seat(name: "Ada", row: 4) |> label print
label seat Seat =
  row = seat.row
  seat.name <> f" in row $row:d"
```

```output
Ada in row 4
```

No other type becomes a `String` by itself.

Two strings are equal when they have the same code points. The same letter can be written with different ones, and then the strings differ. Here the first string is `é` as one code point, and the second is `e` followed by an accent:

```values
"\u{e9}" != "e\u{301}"
```

The module [aiv/text](aiv-text.md) measures and trims strings.

### Nil

The type with a single value, also written `Nil`. It says that there is nothing to tell, as in a failure without a reason. Aiv has no `null`, and a value of another type is never `Nil`.

```aiv
main!Print = "" |> known print
lookup name =
  name == "" -> Error(Nil)
  _ -> Ok(name)
known name = case lookup(name)
  Ok(found) -> found
  Error(Nil) -> "nothing"
```

```output
nothing
```

### List(a)

Any number of elements of one type, in order. The `a` stands for that type, as in `List(Int)`. Two dots put the elements of another list in their place, anywhere in a list and more than once:

```values
[1, 2] != [2, 1]
```

```aiv
main!Print = [first, last, []] |> map(both) map(print)
first = [1, 2]
last = [3]
both ns = [0, ..ns, 9, ..ns] |> map(digit) fold("", add)
digit n = f"$n:d"
add text part = text <> part
```

```output
012912
0393
09
```

Only the lists that something follows are copied. In [a pattern](pattern-matching.md#lists-and-tuples) the dots stand once, at the end.

All elements have the same type:

```aiv
main!Print = [1, "two"] |> first print
first items = case items
  [item, ..] -> item
  _ -> "none"
```

```output
T001 · Expected Int and found String.
```

Read a list with [a pattern](pattern-matching.md#lists-and-tuples). To do something with every element, use one of the functions under [Lists](#lists).

### Tuple

A fixed number of elements, each with its own type, after a `#`. The type of `#("C", 7)` is `#(String, Int)`. A dot and a position read one element, and positions start at zero:

```values
#("C", 7).0 == "C"
#("C", 7).1 == 7
```

A function that reads a position has to say what the tuple holds:

```aiv
main!Print = #("C", 7) |> row print
row seat = seat.0
```

```output
T001 · Reading a part of seat needs the type of seat. Write it in the header, as in seat #(Int, String), or match the tuple with case.
```

### Result(a, b)

A success, `Ok`, with a value of type `a`, or a failure, `Error`, with a value of type `b`. A function that can fail returns one, and its caller handles both cases:

```aiv
main!Print = print(show(half(8)) <> ", " <> show(half(7)))
half n =
  n % 2 == 0 -> Ok(n / 2)
  _ -> Error("odd")
show result = case result
  Ok(n) -> f"$n:d"
  Error(reason) -> reason
```

```output
4, odd
```

`Error` is an ordinary value. It does not stop the program and it does not write to a log.

### BitArray

Raw binary data between `<<` and `>>`, one byte for each number. The suffix `:utf8` turns a string into its bytes:

```values
<<"A":utf8>> == <<65>>
<<"\u{e9}":utf8>> == <<195, 169>>
```

### UtfCodepoint

One Unicode code point. You get one from a pattern over a `BitArray`:

```aiv
main!Print = <<"A":utf8>> |> code print
code bytes = case bytes
  <<c:utf8_codepoint>> -> describe(c)
  _ -> "unknown"
describe c =
  <<c:utf8_codepoint>> == <<"A":utf8>> -> "letter A"
  _ -> "other"
```

```output
letter A
```

## Operators

An operator higher in this table binds more tightly. Parentheses change the order.

| Order | Operators |
|---|---|
| 1 | `*` `/` `%` `*.` `/.` |
| 2 | `+` `-` `+.` `-.` |
| 3 | `<>` |
| 4 | `<` `<=` `>` `>=` `<.` `<=.` `>.` `>=.` |
| 5 | `==` `!=` |
| 6 | `&&` |
| 7 | `||` |

```values
2 + 3 * 4 == 14
(2 + 3) * 4 == 20
True || False && False
```

### Arithmetic with Int

`/` divides and drops the fraction. `%` gives the remainder, with the sign of the first number.

```values
7 - 10 == -3
7 / 3 == 2
7 % 3 == 1
-7 / 3 == -2
-7 % 3 == -1
```

Dividing by zero does not fail. It gives zero, and so does the remainder. Check the divisor first if zero is a mistake in your program.

```values
7 / 0 == 0
7 % 0 == 0
```

### Arithmetic with Float

These operators end in a point. Dividing by zero gives zero here too. `0.0` and `-0.0` are two values, also in a pattern. A zero divisor written as a literal gives `0.0`. A divisor that gets its value from a parameter keeps the sign of its zero. Both operands have to fit in a `Float` before the division.

```values
0.0 != -0.0
2.5 +. 0.5 == 3.0
2.5 -. 1.0 == 1.5
2.5 *. 2.0 == 5.0
5.0 /. 2.0 == 2.5
5.0 /. 0.0 == 0.0
```

### Equality

`==` and `!=` compare two values of the same type, whatever that type is. They look at the whole value, not at where it is stored.

```values
"ada" == "ada"
"Ada" != "ada"
[1, 2] == [1, 2]
#("C", 7) == #("C", 7)
Ok(1) != Error("missing")
```

You cannot compare two values of different types. Aiv does not answer that they are different. It refuses the program:

```aiv
main!Print =
  1 == "1" -> print("same")
  _ -> print("not the same")
```

```output
T001 · Expected Int and found String.
```

### Order

`<`, `<=`, `>` and `>=` compare two `Int` values. With a point at the end they compare two `Float` values.

```values
2 < 3
3 >= 3
2.0 <. 2.5
2.5 >=. 2.5
```

No operator puts two strings in order:

```aiv
main!Print =
  "a" < "b" -> print("first")
  _ -> print("second")
```

```output
T001 · Expected Int and found String.
```

### Logic

`&&` needs both sides to be `True`. `||` needs one of them. `!` turns a `Bool` into its opposite.

```values
True && !False
False || True
!(1 == 2)
```

### Joining strings

`<>` joins two strings. In a pattern it [splits one](pattern-matching.md#numbers-and-strings).

```values
"Aiv" <> "lang" == "Aivlang"
```

## Lists

Six functions go through a list. Their last value is the name of a function, never a value that holds one. Further values follow that name in parentheses, and `#` among them is the position of the element, which starts at zero. The signatures below leave the further values out. The named function runs once for each element, in the order of the list, and the further values are computed once before the first call. The caller has the [effects](effects.md) of the named function.

These names cannot be the name of a function or value of yours.

### map

`map(List(a), f(a) -> b) -> List(b)`

Calls the function for each element and gives a list with the results, in the same order.

```aiv
main!Print = [3, 5] |> map(add(10)) map(label(#)) map(print)
add n more = n + more
label n at = f"$at:d: $n:d"
```

```output
0: 13
1: 15
```

### filter

`filter(List(a), f(a) -> Bool) -> List(a)`

Keeps the elements for which the function gives `True`, in the same order.

```aiv
main!Print = [3, 12, 5, 30] |> filter(over(10)) map(label) map(print)
over n limit = n > limit
label n = f"$n:d"
```

```output
12
30
```

### all

`all(List(a), f(a) -> Bool) -> Bool`

Whether the function gives `True` for every element. It stops at the first `False`. For an empty list it is `True`.

### any

`any(List(a), f(a) -> Bool) -> Bool`

Whether the function gives `True` for at least one element. It stops at the first `True`. For an empty list it is `False`.

```aiv
main!Print = print(f"$every and $one")
every = [3, 12] |> all(over(10)) word
one = [3, 12] |> any(over(10)) word
over n limit = n > limit
word yes =
  yes -> "yes"
  _ -> "no"
```

```output
no and yes
```

### find

`find(List(a), f(a) -> Bool) -> Result(a, Nil)`

The first element for which the function gives `True`, in `Ok`. If there is none, it is `Error(Nil)`.

```aiv
main!Print = [3, 12, 30] |> find(over(10)) label print
over n limit = n > limit
label found = case found
  Ok(n) -> f"$n:d"
  Error(Nil) -> "none"
```

```output
12
```

### fold

`fold(List(a), b, f(b, a) -> b) -> b`

Starts with the second value as the result. The function gets the result so far and the element, and gives the next result. For an empty list the result is the second value.

```aiv
main!Print = ["a", "b", "c"] |> fold("", join(#)) print
join line part at = f"$line$at:d$part"
```

```output
0a1b2c
```
