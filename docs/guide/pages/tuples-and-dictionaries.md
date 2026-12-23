# Tuples and dictionaries

In this guide we keep a few values together in a tuple. Then we create our first project, because dictionaries live in a module and a program has to ask for it.

## Tuples

A tuple starts with `#(`. It has a fixed number of values, and each one can have its own type:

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

This is how a function returns two results. The one that receives them takes them apart with a pattern.

We can also read one position with a dot. Positions start at zero. The function has to say what the tuple holds:

```aiv
main!Print = #("Lima", 4) |> town print
town flight #(String, Int) = flight.0
```

```output
Lima
```

Use a tuple for a result that lives for a moment. If the values travel through the program, declare a type with fields, so that each one has a name.

## A project

So far every program was a single file, and `bin/aivk single` let it print and nothing more. A dictionary is part of a module, [aiv/dict](aiv-dict.md), and a program can use a module only if its project allows it.

This command creates a project in a new folder:

```sh
bin/aivk new shop
```

The source goes in `shop/src/main.aivl`. The file `shop/aiv.toml` says what the program may use. We add `aiv/dict` to the imports:

```toml
entry = "main"

[modules.main]
exports = ["main"]
imports = ["aiv/console", "aiv/dict"]
grants = ["Print"]
```

`entry` is the module where the program starts. `imports` lists the modules that `main` may use, and `grants` what it may do. Printing needs both the module `aiv/console` and the grant `Print`. The file with extension `.aivl` has no import lines.

From here on, when a guide shows an `aiv.toml`, it applies to the programs below it. Run a project with `bin/aivk run shop`.

## Dictionaries

A dictionary finds a value by its key. `dict.new` is an empty one, `dict.insert` adds a value and `dict.get` looks for it:

```aiv
main!Print = print(owner("B7") <> ", " <> owner("B8"))
seats = dict.insert(dict.new, "B7", "Ada")
owner seat = case dict.get(seats, seat)
  Ok(name) -> name
  Error(_) -> "free"
```

```output
Ada, free
```

The key may not be there, so `dict.get` does not give us the value directly. It returns `Ok` with the value or `Error`, and the `case` handles both. We look at this type in the [next guide](results-and-errors.md).

Like every value, a dictionary does not change. `dict.insert` returns a new one:

```aiv
main!Print =
  let first = dict.insert(dict.new, "B7", "Ada")
  let second = dict.insert(first, "B8", "Bo")
  dict.size(first), dict.size(second) |> f"$0:d, then $1:d" print
```

```output
1, then 2
```

A second insert with the same key replaces the value in the new dictionary. Keys and values can have any type, but all the keys have the same one, and so do all the values.

We can fill a dictionary from a list with what we learned in the last guide:

```aiv
main!Print = ["tea", "rum", "tea", "tea"], dict.new |> count label print
count words totals = case words
  [] -> totals
  [word, ..rest] -> count(rest, dict.insert(totals, word, seen(totals, word) + 1))
seen totals word = case dict.get(totals, word)
  Ok(n) -> n
  Error(_) -> 0
label totals =
  let tea = seen(totals, "tea")
  let rum = seen(totals, "rum")
  f"tea $tea:d, rum $rum:d"
```

```output
tea 3, rum 1
```

There is no function that lists the keys of a dictionary. If you need them, keep them in a list as well.
