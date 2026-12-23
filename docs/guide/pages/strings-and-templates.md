# Strings and templates

In this guide we build strings from other values, and we see what happens with a dollar sign.

## Templates

We can join strings with `<>`, but a template is easier to read. It has an `f` before the quotes. Inside it, `$` and a name insert a value:

```aiv
main!Print =
  let seat = "B7"
  let gate = 4
  print(f"Seat $seat, gate $gate:d")
```

```output
Seat B7, gate 4
```

`$seat` inserts a `String`. `$gate:d` inserts an `Int`, written with decimal digits. If we forget the `:d`, Aiv tells us:

```aiv
main!Print =
  let gate = 4
  print(f"Gate $gate")
```

```output
T001 · gate is an Int. A template writes it with :d. Write print(f"Gate $gate:d")
```

These are the only two kinds of value that a template inserts. For anything else, first write a function that turns the value into a string.

## Only names

A template takes names, not expressions. Give the value a name first:

```aiv
main!Print =
  let next = seats + 1
  print(f"Seat $next:d")
seats = 6
```

```output
Seat 7
```

## Dollars

In an ordinary string the dollar is one more character. In a template, write it twice:

```aiv
main!Print =
  let seat = "B7"
  print("It costs $5" <> f" and $seat costs $$8")
```

```output
It costs $5 and B7 costs $8
```

What if we write a name after a dollar and forget the `f`? Aiv does not guess. It shows us the line for each meaning:

```aiv
main!Print =
  let seat = "B7"
  print("Seat $seat")
```

```output
P007 · This String prints $seat as it stands.
    For the value of seat, write print(f"Seat $seat")
    For the characters, write print(f"Seat $$seat")
```

A template without any value is refused too, because an ordinary string does the same:

```aiv
main!Print = print(f"Hello")
```

```output
P007 · Omit f on a plain string.
```

## Special characters

A backslash starts a special character. The most useful ones are `\n` for a new line, `\t` for a tab, `\"` for a quote and `\\` for a backslash. `\u{...}` writes any character by its Unicode number:

```aiv
main!Print = print("\"Caf\u{e9}\"\n\\o/")
```

```output
"Café"
\o/
```

## Measuring and checking a string

Aiv keeps these functions in a module of its own, [aiv/text](aiv-text.md). It counts characters or bytes, removes spaces at both ends and compares a string with a pattern. A program has to ask for a module before it can use it, and [a later guide](tuples-and-dictionaries.md#a-project) shows how.

So far we have called functions one inside the other. When there are several in a row, there is a better way to write them, and it is the topic of the next guide.
