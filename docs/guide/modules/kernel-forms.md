# Kernel forms

The forms that make up the syntax of Aiv: definitions, choices, chains and templates.

These forms belong to the language, and no module can change them. The types and operators that work with them are in [Kernel](kernel.md). For a slower explanation of each form, follow the links to the guides.

## Definitions

### Function

A name in the first column, its parameters, `=` and the result. Spaces separate the parameters.

```aiv
main!Print = print(board("Lima", "B2") <> ".")
board town gate = town <> " at " <> gate
```

```output
Lima at B2.
```

See the guide on [functions](functions.md).

### Value

A definition without parameters or effects. Its name alone is the value.

```aiv
main!Print = print(greeting)
greeting = "Hello"
```

```output
Hello
```

### Type

A type with fields has a name and its fields in parentheses. A type with alternatives has `=` and separates them with `|`. Lowercase letters in parentheses stand for types that are decided later.

```aiv
Order(id String, stage Stage)
Stage = Paid | Held(String)
Tree(a) = Leaf | Node(left Tree(a), value a, right Tree(a))
main!Print = Node(left: Leaf, value: 3, right: Leaf) |> sum show print
sum tree = case tree
  Leaf -> 0
  Node(left, value, right) -> sum(left) + value + sum(right)
show n = f"$n:d"
```

```output
3
```

See the guide on [declaring types](declaring-types.md).

### Effects

Write `!` immediately after the function name and list the effects in alphabetical order, separated by commas. The parameters come after the list. `aivk build` moves a list from another place of the header to the name.

```aiv
main!Print = announce("Lima")
announce!Print town = print("To " <> town)
```

```output
To Lima
```

See the guide on [effects](effects.md).

### Annotation

A type after the name of a parameter. It is needed when the function alone does not say the type. If only one type fits, `aivk build` adds it. If several fit, Aiv asks you for one. If the function already says the type, `aivk build` takes it away.

```aiv
Order(id String, total Int)
main!Print = Order(id: "a7", total: 30) |> label print
label order Order = order.id
```

```output
a7
```

## Inside a function

### Call

The name, and the values in parentheses with commas between them. The parenthesis touches the name.

```aiv
main!Print = print("Hello")
```

```output
Hello
```

### Name

Gives a name to a value. Each one has its own line, and the last line of the function is its result.

```aiv
main!Print = 3 |> bill print
bill seats =
  price = seats * 8
  total = price + 2
  f"$total:d euros"
```

```output
26 euros
```

The name `_` ignores the value. Use it for a call with an effect whose result you do not need:

```aiv
main!Print =
  _ = print("Board now")
  print("Doors closing")
```

```output
Board now
Doors closing
```

### Decision rows

One row for each result, with a condition and an arrow. The first row whose condition is `True` gives the result, and the last row starts with `_`.

```aiv
main!Print = 6 |> status print
status minutes =
  minutes < 10 -> "Board"
  _ -> "Wait"
```

```output
Board
```

See the guide on [decision rows and case](decision-rows-and-case.md).

### case

Compares a value with patterns, from top to bottom. The rows have to cover every value.

```aiv
main!Print = 4 |> Ok show print
show result = case result
  Ok(n) if n > 3 -> "many"
  Ok(_) -> "a few"
  Error(reason) -> reason
```

```output
many
```

A `case` can look at several values at once. Each row then has one pattern for each value:

```aiv
main!Print = True, 2 |> gate print
gate open hall = case open, hall
  True, 1 -> "Use the north door"
  True, _ -> "Use the south door"
  False, _ -> "Closed today"
```

```output
Use the south door
```

See [Patterns and guards](patterns-and-guards.md) for everything that can stand in a row.

### Steps below an arrow

A row can end with its arrow. The lines below it go two spaces further in. They name values, and the last one is the result.

```aiv
main!Print = [3, 4] |> sum show print
show n = f"$n:d"
sum numbers = case numbers
  [] -> 0
  [n, ..rest] ->
    below = sum(rest)
    n + below
```

```output
7
```

### Chain

A value, `|>` and two or more functions, separated by spaces. Each function receives the result of the one before as its first value.

```aiv
main!Print = "Lima" |> label wrap("<", ">") print
label town = "To " <> town
wrap line left right = left <> line <> right
```

```output
<To Lima>
```

See the guide on [chains](chains.md).

### Template

A string with an `f` in front. `$name` inserts a `String`, `$name:d` an `Int` and `$$` a dollar.

```aiv
main!Print =
  seat = "B7"
  price = 8
  print(f"Seat $seat costs $$$price:d")
```

```output
Seat B7 costs $8
```

At the start of a chain, `$0`, `$1` and so on stand for the values before the `|>`. A second number reads a position of a tuple:

```aiv
main!Print = "Lima", #("B2", 4) |> f"$0 at $1.0, in $1.1:d minutes" print
```

```output
Lima at B2, in 4 minutes
```

See the guide on [strings and templates](strings-and-templates.md).

### Building a value

The name of the type or alternative, and its fields with a colon. A single value goes alone. Two dots copy the other fields from a value that exists.

```aiv
Order(id String, total Int, paid Bool)
main!Print = Order(id: "a7", total: 30, paid: False) |> pay label print
pay order = Order(..order, paid: True)
label order Order =
  order.paid -> order.id <> " is paid"
  _ -> order.id <> " is open"
```

```output
a7 is paid
```

### Reading a part

A dot and the name of a field, or a dot and a position of a tuple. Positions start at zero.

```values
#("C", 7).0 == "C"
#("C", 7).1 == 7
```

### Hole

A `?` in the place of something that is not written yet. A program with a hole does not run, and Aiv says which type is missing.

```aiv
main!Print = print("Hello " <> ?)
```

```output
P011 · One hole is left. ? String
```

## JSON

These two forms need the module [aiv/json](aiv-json.md).

```forms
aivk form modules/main exports=main imports=aiv/console,aiv/json grants=Print
```

### Object

`#{` and `}` around fields with a colon. A name that is not an ordinary word goes in quotes.

```values
#{seats: 3, "row-name": "B"} == json.obj([#("row-name", json.str("B")), #("seats", json.num(3))])
```

### Field of an object

A name, `@` and the name of the field. The value in parentheses is the default, and it also decides the type.

```aiv
main!Print =
  order = #{trip: #{town: "Lima"}, seats: 3}
  order@trip@town("unknown"), order@seats(0) |> f"$0, $1:d seats" print
```

```output
Lima, 3 seats
```
