# What is computed and when

In this guide we look at what a built program does with each definition. Some values are ready before the program starts, others are computed at every use, and a name that changes cannot be written at all. The guide describes a program that `aivk build` makes for the Erlang virtual machine.

## A value is a function without parameters

This project has two modules. `price` exports four values and one function:

```toml
entry = "main"

[modules.main]
exports = ["main", "heading"]
imports = ["aiv/console", "price"]
grants = ["Print"]

[modules.price]
exports = ["title", "each", "label", "fares", "total"]
imports = ["aiv/dict"]
```

```aiv price
title = "Fares"
each = 4 * 2
label = title <> note
note = " of the day"
fares = fill(3, dict.new)
total seats = seats * each
fill seat table = case seat
  0 -> table
  _ -> fill(seat - 1, dict.insert(table, seat, seat * each))
```

```aiv main
main!Print = 3 |> price.total line print
line sum = f"$sum:d euros, " <> heading
heading = price.title <> " today"
```

`aivk context` lists what a module has:

```run
aivk run shop
aivk context price shop
```

```output
24 euros, Fares today
price · direct grants {}
Local functions
  price.each  fn() -> Int ! {}
  price.fares  fn() -> Dict(Int, Int) ! {}
  price.fill  fn(Int, Dict(Int, Int)) -> Dict(Int, Int) ! {}
  price.label  fn() -> String ! {}
  price.note  fn() -> String ! {}
  price.title  fn() -> String ! {}
  price.total  fn(Int) -> Int ! {}
...
```

`title` and `total` have the same shape in that list: `fn`, the types of the parameters, the type of the result, and the effects between braces. Aiv has one kind of definition, and a value is a function that takes nothing. So a use of `title` means a call.

That does not mean that every use computes the value, or that the built program always makes the call.

## What the build works out

The repository has a small program that asks a built project about a definition without parameters. We write `$AIV` for the folder of the repository:

```run
aivk build shop
escript $AIV/tools/cli/tests/fixtures/definitions.escript shop/build/main.escript price.title price.each price.label
```

```output
Built · …
price.title is a constant
price.each is a constant
price.label is a constant
```

The build multiplied `4 * 2` and joined the two strings of `label`. The built module holds `8` and `Fares of the day`, and a use hands over what is there. It computes nothing and takes no memory, however often the program uses the name. That is what the answer calls a constant.

`note` is private and `title` is exported, and that makes no difference here. The build works out a value from what is written in its module: strings, numbers, `True` and `False`, tuples, records and lists, and what operators, [templates](strings-and-templates.md) and [decision rows](decision-rows-and-case.md) make of them. A short function of the same module that does not call itself is no obstacle either, because the build puts its body in the place of the call. The test at the end of this page has one value of each kind.

## What is computed at each use

`fares` is different:

```run
escript $AIV/tools/cli/tests/fixtures/definitions.escript shop/build/main.escript price.fares price.fares=aiv/dict.insert/3
```

```output
price.fares is computed at each use
price.fares calls aiv/dict.insert 3 times
```

The second question has a `=`. It counts how often one use of the name before the `=` calls the function after it. The `/3` is the number of parameters of `dict.insert`, and not a number of calls. `fares` builds its dictionary again every time the program uses the name.

Three things keep the build from working out a value:

- A function that calls itself, as `fill` does.
- A function of another module. Aiv's own modules count too, and here it is `dict.insert`. We know one exception: the build works out `list.length` of a list that it has worked out.
- A long function of the same module. The build puts the body of a short function in the place of the call, and it calls a long one. The Erlang compiler decides where short ends, and nothing in the program shows it. The question above answers it for one value.

The build takes one module at a time. `label` joins the title to a string inside `price`, and `heading` does the same from `main`:

```run
escript $AIV/tools/cli/tests/fixtures/definitions.escript shop/build/main.escript price.label=price.title/0 main.heading main.heading=price.title/0
```

```output
price.label calls price.title 0 times
main.heading is computed at each use
main.heading calls price.title 1 time
```

Inside `price` the build knows what `title` is. From `main` it only knows that `price` has a function with that name. So `heading` calls it and joins the two strings at each use. The call is cheap, because `title` is a constant.

## Where it counts

Used once, `fares` costs one dictionary. The cost grows when the use stands in a function that runs many times. This module adds up the fares of a thousand seats:

```toml
entry = "main"

[modules.main]
exports = ["main"]
imports = ["aiv/console", "price"]
grants = ["Print"]

[modules.price]
exports = ["sum"]
imports = ["aiv/dict"]
```

```aiv price
sum = add(1000, 0)
add seat total = case seat
  0 -> total
  _ -> add(seat - 1, total + fare(seat))
fare seat = case dict.get(fares, seat)
  Ok(amount) -> amount
  Error(_) -> 0
fares = fill(1000, dict.new)
fill seat table = case seat
  0 -> table
  _ -> fill(seat - 1, dict.insert(table, seat, seat * 8))
```

```aiv main
main!Print = price.sum |> line print
line sum = f"$sum:d euros"
```

```run
aivk build shop
escript shop/build/main.escript
escript $AIV/tools/cli/tests/fixtures/definitions.escript shop/build/main.escript price.sum=aiv/dict.insert/3
```

```output
Built · …
4004000 euros
price.sum calls aiv/dict.insert 1000000 times
```

`fare` uses `fares` once for each seat. So the program builds a thousand dictionaries of a thousand fares to add them up once. Aiv does not report this. The result is right, and only the work is wasted.

The value of a parameter is computed once, before the call. So we hand the dictionary to the functions that need it:

```aiv price
sum = add(fares, 1000, 0)
add table seat total = case seat
  0 -> total
  _ -> add(table, seat - 1, total + fare(table, seat))
fare table seat = case dict.get(table, seat)
  Ok(amount) -> amount
  Error(_) -> 0
fares = fill(1000, dict.new)
fill seat table = case seat
  0 -> table
  _ -> fill(seat - 1, dict.insert(table, seat, seat * 8))
```

```run
aivk build shop
escript shop/build/main.escript
escript $AIV/tools/cli/tests/fixtures/definitions.escript shop/build/main.escript price.sum=aiv/dict.insert/3
```

```output
Built · …
4004000 euros
price.sum calls aiv/dict.insert 1000 times
```

The value of a [name inside a function](functions.md#names-inside-a-function) is computed once in each call of that function. So a name for the dictionary in `sum`, on a line before the call of `add`, builds it once too. A name in `fare` would not help, because `fare` runs once for each seat.

## A name that changes

Nothing in Aiv changes the value of a name. Inside a function, a line can use a name again, and that creates a new one for the lines below it:

```aiv
main!Print =
  seats = 2
  print(f"$seats:d of " <> all)
seats = 40
all = f"$seats:d"
```

```output
2 of 40
```

The `seats` of `main` hides the other one in the line below it. `all` still finds 40. Outside a function a name can have only one definition:

```aiv
main!Print = print(f"$seats:d")
seats = 40
seats = 39
```

```output
P003 · Duplicate equation for seats.
```

So a value that changes while the program runs is not a definition. It lives outside the program, for example in a [store](effects.md#following-the-calls), and reading it is an effect. Here we write `left` as if it were a value:

```toml
entry = "main"

[modules.main]
exports = ["main"]
imports = ["aiv/console", "aiv/store"]
grants = ["Print", "Read", "Write"]
```

```aiv main
main!Print,Read,Write =
  _ = store.put("seats", "3")
  before = left
  _ = store.put("seats", "2")
  print(before <> " then " <> left)
left = case store.get("seats")
  Ok(text) -> text
  Error(_) -> "none"
```

```run
aivk build shop
cat shop/src/main.aivl
escript shop/build/main.escript
```

```output
E208 · main.left has the effect Read (main.left → aiv/store.get), and its header does not name it. So the exported main.main performs it. Is this intended? If it is, do nothing, because aivk build writes it in the headers, or name it there. If it is not, remove the call main.left → aiv/store.get.
Corrected src/main.aivl · 3 lines · header of left
Built · …
main!Print,Read,Write =
  _ = store.put("seats", "3")
  before = left()
  _ = store.put("seats", "2")
  print(before <> " then " <> left())
left!Read = case store.get("seats")
  Ok(text) -> text
  Error(_) -> "none"
3 then 2
```

`aivk` saw that `left` reads the store and [asked whether we meant it](effects.md#when-a-private-function-does-not-say-it). The build then wrote `!Read` after the name and `()` at each use. A definition with an effect is never a constant. Each `left()` reads the store again, and that is why the two uses give different answers.

## In short

| What you write | What it is in the built program | What a use does |
|---|---|---|
| A value that the build can work out | A function that returns a constant of its module | Takes the constant and computes nothing |
| A value that needs a function that calls itself, a long function or a function of another module, apart from the exception above | A function that computes the value | Computes the value again |
| A definition with parameters | A function | Computes its result |
| A definition with an effect and without parameters | A function that you call with `()` | Performs the effect again |
| A name inside a function | The result of one line | Uses the result, which each call of the function computes once |
| A name that changes | Nothing, because Aiv has none | |

@checks tools/cli/tests/definitions.rs

In the last guide of this group we use what we know to write a program that answers requests.
