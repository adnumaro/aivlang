# Patterns and guards

This page lists every pattern and everything that a guard can hold. The guide on [pattern matching](pattern-matching.md) explains how to use them.

## Patterns

| Pattern | Matches |
|---|---|
| `_` | anything |
| `name` | anything, and calls it `name` |
| `_name` | anything, with a name that says what you are leaving out |
| `42`, `2.5`, `"Lima"`, `True`, `Nil` | exactly that value |
| `"seat:" <> rest` | a string that starts like this, and calls the end `rest` |
| `Free` | that alternative |
| `Held(name)` | that alternative, and takes its only value |
| `Order(id, total: 30, ..)` | a value with fields, by the names of its fields |
| `#(row, 1)` | a tuple with that number of elements |
| `[]` | the empty list |
| `[first, second]` | a list of exactly two elements |
| `[first, ..]` | a list with at least one element |
| `[first, ..rest]` | the same, and calls the others `rest` |
| `<<1, rest:bits>>` | binary data that starts like this |
| `1 | 2` | any of these patterns |
| `[_, ..] as all` | the pattern, and calls the whole value `all` |

Patterns can hold other patterns. Here one takes a name out of the first element of a list, and gives a name to the whole list as well:

```aiv
Seat = Free | Held(String)
main!Print = [Held("Ada"), Free] |> first print
first seats = case seats
  [Held(name), ..] as all if all != [] -> name
  _ -> "nobody"
```

```output
Ada
```

If two patterns share a row, both have to give the same names:

```aiv
main!Print = print(side(#(1, "Ada")) <> " and " <> side(#(2, "Bo")))
side place = case place
  #(1, name) | #(2, name) -> name <> " sits in front"
  #(_, name) -> name <> " sits behind"
```

```output
Ada sits in front and Bo sits in front
```

A pattern for binary data can take a number of bits:

```aiv
main!Print = <<255, 1>> |> high print
high data = case data
  <<n:size(4), _:bits>> -> f"$n:d"
  _ -> "too short"
```

```output
15
```

## Several values at once

A `case` with commas compares several values. Each row has one pattern for each of them:

```aiv
main!Print = Ok(3), Error("late") |> both print
both a b = case a, b
  Ok(_), Ok(_) -> "Both arrived"
  Error(why), _ | _, Error(why) -> "One is " <> why
```

```output
One is late
```

## What the rows have to cover

The rows of a `case` cover every value of the type. A row with a guard does not count, because its condition can be `False`. For numbers and strings, that means a last row with `_` or a name.

Aiv says which rows are missing. It does not warn about a row that can never be reached.

## Guards

A guard is a condition after `if`. It can hold:

- names, including values of this module and of the modules it imports
- literals, tuples, lists and alternatives, as in `if result == Ok(1)`
- every operator, such as `==`, `<`, `+`, `<>`, `&&` and `!`
- fields of a value whose type is known, as in `if order.total > 30`

```aiv
Order(id String, total Int)
main!Print = Order(id: "a7", total: 45) |> Ok review print
limit = 40
review result Result(Order, Nil) = case result
  Ok(order) if order.total > limit && order.id != "" -> "Ask a manager"
  Ok(_) -> "Go ahead"
  Error(Nil) -> "No order"
```

```output
Ask a manager
```

A division by zero gives zero in a guard too:

```aiv
main!Print = 9, 0 |> share print
share seats tables = case seats
  n if n / tables > 4 -> "Too many"
  _ -> "Fine"
```

```output
Fine
```

A row does not apply if its guard makes a `Float` too large. In `x *. x /. 0.0 == 0.0`, the product has to fit first, even though the divisor is zero.

It cannot call a function that takes values, and in a list it has two dots only at the end. Calculate the result first and give it a name:

```aiv
main!Print = 3 |> size print
small n = n < 10
size n =
  is_small = small(n)
  case n
    0 -> "none"
    _ if is_small -> "few"
    _ -> "many"
```

```output
few
```
