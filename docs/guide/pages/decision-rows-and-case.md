# Decision rows and case

In this guide we choose between several results, first with conditions and then by comparing one value.

## Decision rows

Aiv has no `if` expression. A function that depends on a condition has one row for each result:

```aiv
main!Print = print(status(6) <> ", " <> status(20) <> ", " <> status(45))
status minutes =
  minutes < 10 -> "Board"
  minutes < 30 -> "Wait"
  _ -> "Check back"
```

```output
Board, Wait, Check back
```

Each row has a condition, an arrow and a result. Aiv reads them from top to bottom and takes the first one whose condition is `True`. Six minutes satisfy the first two conditions here, and the first row wins.

The last row starts with `_` and covers everything else. It is always there, so a function never ends without a result:

```aiv
main!Print = 6 |> status print
status minutes =
  minutes < 10 -> "Board"
  minutes >= 10 -> "Wait"
```

```output
P003 · Finish the decision with '_ -> result'. Write _ -> ?
```

If you come from another language, you may write an `if` by habit. If it says what happens in both cases, it means the same as two rows, and `aivk build` writes them:

```aiv
main!Print = 6 |> status print
status minutes =
  if minutes < 10 {
    "Board"
  } else {
    "Wait"
  }
```

```output
Board
```

```built
main!Print = 6 |> status print
status minutes =
  minutes < 10 -> "Board"
  _ -> "Wait"
```

It may also have a `return` in each branch. An `if` that ends with a `return` needs no `else`, because the lines below it say what happens otherwise:

```aiv
main!Print = 6 |> status print
status minutes =
  if minutes < 10 {
    return "Board"
  }
  return "Wait"
```

```output
Board
```

```built
main!Print = 6 |> status print
status minutes =
  minutes < 10 -> "Board"
  _ -> "Wait"
```

An `if` with neither an `else` nor a `return` is refused, because only its author knows the other result:

```aiv
main!Print = 6 |> status print
status minutes =
  if minutes < 10 then "Board"
```

```output
P007 · This if has no else. Write one row for each condition, as in x > 1 -> "a", and end with _ -> for the rest.
```

## A condition is already a value

A function that answers yes or no does not need rows. Its condition is the result:

```aiv
main!Print = 4, True |> sign print
open seats sold_out = seats > 0 && !sold_out
sign seats sold_out =
  open(seats, sold_out) -> "Come in"
  _ -> "Sorry"
```

```output
Sorry
```

## Case

When every row would compare the same value, `case` is shorter:

```aiv
main!Print = print(floor(0) <> ", " <> floor(1) <> ", " <> floor(7))
floor n = case n
  0 -> "ground floor"
  1 -> "first floor"
  _ -> f"floor $n:d"
```

```output
ground floor, first floor, floor 7
```

`case` can do much more than compare. It can look inside a value and take its parts, and the next guide is about that.

Behind `case` stands one value or a call. A [chain](chains.md#when-not-to-use-one) cannot stand there, so write one that ends with the function of the `case`.

Use rows for conditions, such as `minutes < 10`. Use `case` for the shape or the exact value of one thing.

## Several steps inside one row

A row can hold a chain:

```aiv
main!Print = True |> sign print
sign open =
  open -> "Lima" |> label frame
  _ -> "Closed"
label town = "To " <> town
frame line = "[" <> line <> "]"
```

```output
[To Lima]
```

A row can also give names to values first. The arrow ends the line, and the steps go below it, two spaces further in:

```aiv
main!Print = 3, True |> bill print
bill seats member =
  member ->
    price = seats * 8
    total = price - 5
    f"$total:d with discount"
  _ ->
    total = seats * 8
    f"$total:d"
```

```output
19 with discount
```

In the same way, a row can continue with a `case`:

```aiv
main!Print = 2, True |> gate print
gate hall open =
  open -> case hall
    1 -> "Use the north door"
    _ -> "Use the south door"
  _ -> "Closed today"
```

```output
Use the south door
```

When rows inside rows get hard to follow, move the inner part to a function with a good name.
