# Pattern matching

In this guide we use `case` to choose a result by the shape of a value, and to take a value apart while we do it.

## Choosing by shape

A seat in a theater is free, or somebody holds it. We can say so with a type that has two alternatives, and then ask who the owner is:

```aiv
Seat = Free | Held(String)
main!Print = "Ada" |> Held owner print
owner seat = case seat
  Free -> "available"
  Held(name) -> name
```

```output
Ada
```

Each row under `case` has a *pattern*, an arrow and a result. Aiv reads the rows from top to bottom and takes the first one that matches. `Held(name)` matches a seat that is held, and `name` becomes the string inside it.

A `case` has to cover every alternative. Let's remove the row for `Free`:

```aiv
Seat = Free | Held(String)
main!Print = "Ada" |> Held owner print
owner seat = case seat
  Held(name) -> name
```

```output
T001 · This case lacks rows. Add
    Free -> ?
```

The message gives us the missing row, with a `?` where our result goes. If we add a third alternative to `Seat` one day, Aiv will point at every `case` that forgets it.

When several alternatives share a result, `_` matches whatever is left:

```aiv
Seat = Free | Held(String) | Broken
main!Print = Broken |> owner print
owner seat = case seat
  Held(name) -> name
  _ -> "nobody"
```

```output
nobody
```

Put `_` in the last row. Aiv does not warn about rows that come after it, and they never run. Remember too that a `_` also takes the alternatives you add later, so the compiler can no longer point at this `case`.

## Numbers and strings

A pattern can be a plain value. A single `|` joins the values that share a result:

```aiv
main!Print = print(section(2) <> " " <> section(9))
section row = case row
  1 | 2 -> "front"
  _ -> "back"
```

```output
front back
```

A string can also match by its beginning, and the pattern keeps the rest:

```aiv
main!Print = "seat:B7" |> read print
read code = case code
  "seat:" <> id -> id
  _ -> "invalid"
```

```output
B7
```

This works only from the start of the string. Aiv refuses a pattern that looks for an ending:

```aiv
main!Print = "B7:seat" |> read print
read code = case code
  id <> ":seat" -> id
  _ -> "invalid"
```

```output
P003 · A pattern for text starts with a literal, as in "id-" <> rest. For one character of any kind, count or split the text first.
```

## Fields

We match a value with several fields by the names of its fields:

```aiv
Order(id String, total Int, paid Bool)
main!Print = Order(id: "a7", total: 30, paid: False) |> label print
label order = case order
  Order(id, paid: True, ..) -> id <> " is paid"
  Order(id, total, ..) -> f"$id owes $total:d"
```

```output
a7 owes 30
```

`id` on its own takes the field `id` and gives us its value under the same name. `paid: True` matches only when that field is `True`. The two dots say that we skip the other fields on purpose. Without them, Aiv asks for the fields we left out:

```aiv
Order(id String, total Int, paid Bool)
main!Print = Order(id: "a7", total: 30, paid: False) |> label print
label order = case order
  Order(id) -> id
```

```output
P009 · Write each field of Order(id String, total Int, paid Bool) by name. Missing total, paid. Only a pattern can end with .. to skip fields.
```

## Lists and tuples

A pattern for a list says how many elements it expects. A final `..` accepts any number of others:

```aiv
main!Print = ["Ada", "Bo", "Cy"] |> queue print
queue names = case names
  [] -> "nobody"
  [name] -> name <> " alone"
  [name, next, ..] -> name <> ", then " <> next
```

```output
Ada, then Bo
```

A tuple has a fixed number of elements, so its pattern names them all:

```aiv
main!Print = #("C", 7) |> seat print
seat place = case place
  #(row, 1) -> row <> ", by the aisle"
  #(row, number) -> f"$row$number:d"
```

```output
C7
```

This is also how a function gives back two results. It returns a tuple, and the function that receives it takes it apart:

```aiv
main!Print = 26, 8 |> divide label print
divide people size = #(people / size, people % size)
label result = case result
  #(tables, 0) -> f"$tables:d full tables"
  #(tables, left) -> f"$tables:d full tables, $left:d people left"
```

```output
3 full tables, 2 people left
```

Patterns can sit inside other patterns. This one looks for a held seat in the second place of a list, and `_` stands for a first element that we do not need:

```aiv
Seat = Free | Held(String)
main!Print = [Free, Held("Ada")] |> second print
second seats = case seats
  [_, Held(name), ..] -> name
  _ -> "nobody"
```

```output
Ada
```

## Guards

Sometimes the shape is not enough. An `if` after the pattern adds a condition, which we call a *guard*:

```aiv
main!Print = print(size(3) <> " " <> size(12) <> " " <> size(0))
size n = case n
  0 -> "none"
  k if k < 10 -> "few"
  _ -> "many"
```

```output
few many none
```

Aiv does not work out whether a set of guards covers every value. Even when ours do, we have to finish with a row that has no guard:

```aiv
main!Print = 3 |> size print
size n = case n
  k if k < 10 -> "few"
  k if k >= 10 -> "many"
```

```output
T001 · This case lacks rows. Add
    _ -> ?
```

A guard can compare values and combine conditions. It cannot call a function that takes arguments:

```aiv
main!Print = 3 |> size print
small n = n < 10
size n = case n
  k if small(k) -> "few"
  _ -> "many"
```

```output
P003 · Unsupported expression
  Functions cannot be called in clause guards.
```

## A name in a pattern is always new

It is tempting to use a name that already has a value, and to expect the pattern to compare with it. Here we want to let `admin` see everything:

```aiv
User(id String, by String)
main!Print = User(id: "root", by: "ana") |> access print
admin = "root"
access user = case user
  User(id: admin, ..) -> "all"
  User(by, ..) -> by
```

```output
P012 · admin is a value of main. A pattern does not compare with it: here admin is a new name that takes anything.
    To compare, write User(id, ..) if id == admin -> "all"
    To take anything, write User(id, ..) -> "all"
```

A name in a pattern takes any value, so this row would have given access to every user. Aiv cannot know which of the two we meant. It refuses the program and shows both. We wanted to compare, so we use the guard:

```aiv
User(id String, by String)
main!Print = User(id: "root", by: "ana") |> access print
admin = "root"
access user = case user
  User(id, ..) if id == admin -> "all"
  User(by, ..) -> by
```

```output
all
```

We have used a few types with alternatives and fields along the way. The next guide shows how to [declare them](declaring-types.md).
