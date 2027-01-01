# Repairing a project

In this guide we correct a program with the help of the Kit. It corrects some mistakes itself. It proposes a correction for others, and for the rest it says what it found and leaves the choice to you.

## What the Kit corrects itself

Aiv aims to have one way to write each thing. If a program has another one, the Kit accepts it when three things are true. It knows the complete correction, no other one is possible, and the correction does not decide what the program does.

`aivk check` and `aivk run` then go on with the corrected program and, with one exception below, say nothing about it. They do not touch your files. `aivk build` writes the corrections into them before it generates the program, and says what it wrote:

```forms
aivk form modules/main exports=main imports=aiv/console grants=Print
```

```aiv main
main!Print =
  let seats = free(12, 9)
  print f"$seats seats left"
fn free(all: Int, taken: Int) -> Int { all - taken }
```

```run
aivk check shop
aivk run shop
aivk build shop
cat shop/src/main.aivl
```

```output
OK · 1 module · 2 functions · types, architecture, and effects
3 seats left
Corrected src/main.aivl · 3 lines
  1 line in src/main.aivl · A name needs no let.
    -   let seats = free(12, 9)
    +   seats = free(12, 9)
  1 line in src/main.aivl · seats is an Int. A template writes it with :d.
  1 line in src/main.aivl · print is called like every function.
    -   print f"$seats seats left"
    +   print(f"$seats:d seats left")
  1 line in src/main.aivl · An equation starts with its name.
  1 line in src/main.aivl · Use indented case arms or leading bindings. Braces in equations are for #{...} only.
  1 line in src/main.aivl · The type of all is inferred without this annotation.
    - fn free(all: Int, taken: Int) -> Int { all - taken }
    + free all taken = all - taken
The files on disk have the new lines. A copy from before this build is out of date.
Built · …
main!Print =
  seats = free(12, 9)
  print(f"$seats:d seats left")
free all taken = all - taken
```

Each kind of correction has one line, with the number of lines of your files that had it and the files. Only the effects that a build writes in the first line of a private function have no line of their own, because the first line of the report names those functions. Below it stands one example from your source, before and after. Kinds with the same example stand together above it. So an agent that wrote the program reads the right form once and can write the next row in it. The line about the files on disk is for an agent that edits by exact text: the rows that it remembers can be gone.

A few more examples:

| You write | `aivk build` leaves |
|---|---|
| `ready()` for a value | `ready` |
| `say town = print(town)` for a function that is not exported | `say!Print town = print(town)` |
| `label!Clock town = "To " <> town` for a function that is not exported | `label town = "To " <> town` |
| `say town!Print = print(town)`, `say !Print town = print(town)` | `say!Print town = print(town)` |
| `say!Print("Lima")` in a call | `say("Lima")` |
| `print(label("Lima"))` | a [chain](chains.md) |
| `"To " + town` with two strings | `"To " <> town` |
| `print "Lima"` | `print("Lima")` |
| `print(7)` | `print("7")` |
| `print(seats)` for an integer | `print(f"$seats:d")` |
| `2 * 1.5` | `2.0 *. 1.5` |
| `n > 1 => "many"` | `n > 1 -> "many"` |
| `else -> "one"` | `_ -> "one"` |
| `if n > 1 then "many" else "one"` | a row for each result |
| `f"$town:d"` for a string | `f"$town"` |
| `// a comment` | nothing |
| `Order(id: id, total: 3)` | `Order(id, total: 3)` |

[Forms of other languages](syntax-reference.md#forms-of-other-languages) has more of them.

The Kit asks you about one kind of correction. If a change gives a private function an [effect](effects.md#when-a-private-function-does-not-say-it) that its first line does not name, the next `aivk check`, `aivk run`, `aivk build` or `aivk bundle` that accepts the project asks about it once, with the code `E208`. It says which other functions have the effect because of that and asks whether you intended it. The question does not stop the command. When a build writes the first line of a private function because of its effects, its report names the function after the number of lines, as in `2 lines · headers of board, label`.

When any of the three things is not true, the program is refused as always. So the Kit makes up a name only for [a nested part of a page](html-pages.md#a-name-for-each-part), never chooses between two types that fit and never fills in a row that nobody wrote. If the program has another mistake, `aivk check` reports only that one, at its place in your file, and `aivk build` writes nothing.

`aivk build` writes no corrections if it refuses the program, with one exception. If the program only lacks the signature on a [contract](contracts.md), `aivk build` writes the corrections and then refuses the program. So the operator signs the corrected files. A file that somebody has already signed stays as it was signed, and `aivk build` says so and builds from the corrected text.

The rest of this guide is about the mistakes that the Kit does not correct itself. We use this project:

```forms
aivk form modules/main exports=main imports=aiv/console,price calls=price.total grants=Print
aivk form modules/price exports=total
```

```aiv price
total seats member =
  price = seats * 8
  member && seats > 2 -> disocunt(price)
  _ -> price
discount price = price - 5
```

```aiv main
main!Print = 3, True |> price.total label print
label total = f"$total:d euros"
```

## Looking first

`aivk repair` checks the project and proposes corrections for what the Kit does not correct itself. It does not change anything yet:

```run exit=1
aivk repair shop
```

```output
{"base":"…","diagnostics":[
  {"actions":[{"action":"repair","class":"name",
    "edits":[{"file":"src/price.aivl","from":"disocunt","start":66,"to":"discount"}],
    "id":"…","remaining":[]}],
   "code":"T001","column":26,…,"file":"src/price.aivl","line":3,…}],
 …,"ok":false,…}
```

The answer is JSON. In `diagnostics` there is one entry for each mistake, with its place. Here the Kit found that we swapped two letters in `discount`. It has already tried the correction in memory. The list `remaining` is empty, so after it the whole project is correct.

## Applying a correction

To apply it, we pass the `base` and the `id` from that answer:

```run
aivk repair shop --base BASE --apply ID
aivk run shop
```

```output
{"applied":"…","base":"…","diagnostics":[],…,"ok":true}
19 euros
```

`base` identifies the exact state of the project. If somebody has changed a file since you looked, the Kit refuses to write, and you look again.

## When there is a choice

Now the last row has a name that nobody knows, and two others would fit:

```aiv price
total seats member =
  price = seats * 8
  member && seats > 2 -> discount(price)
  _ -> amount
discount price = price - 5
```

```run exit=1
aivk repair shop
```

```output
{"base":"…","diagnostics":[
  {"actions":[{"action":"decide",
    "reason":"2 names fit here. Nothing in the project chooses between them."}],
   "code":"T001","column":8,"expected":{"names":["price","seats"]},
   "file":"src/price.aivl","line":4,…}],
 …}
```

The action is `decide` and not `repair`. Both names have the right type, and only the author knows which one is meant.

The Kit never repairs a contract either. If a function needs a permission that the module does not have, the answer has the `aivk form` command that would give it, and a person decides whether to run it.

A repair makes the program compile. It does not make it right. The Kit compares letters and types, so read the change before you apply it.

## Leaving a hole

A program does not have to be complete to be checked. Write `?` where something is missing:

```aiv price
total seats member =
  price = seats * 8
  member && seats > 2 -> discount(price)
  _ -> price
discount price = ?
```

```run
aivk check shop
```

```output
P011 · One hole is left. ? Int from price
  src/price.aivl:5:18
  | discount price = ?
  |                  ^
```

Everything else is fine, and the hole needs an `Int`. The names that you can use there follow. A program with a hole does not run and cannot be built, so nobody can forget one.

## Starting with the outline

`aivk skeleton` writes the outline of a function. If you name a module, it writes every function that the module calls and does not have yet. Here `price` uses two that do not exist:

```aiv price
total seats member =
  price = seats * 8
  member -> price |> discount rounded
  _ -> price
```

```run
aivk skeleton price shop
```

```output
discount price = ?
rounded price = ?
```

It has already worked out that both take one value. Names that you have to choose, such as `price` here, are a first idea.

With the name of a function and one of its parameters, it writes a row for each value that the parameter can have:

```aiv price
total seats member =
  price = seats * 8
  member && seats > 2 -> discount(price, "gold")
  _ -> price
discount price card = ?
```

```run
aivk skeleton price.total shop --case member
```

```output
total seats member =
  member -> ?
  _ -> ?
```

The command only prints. Copy what you want to keep.
