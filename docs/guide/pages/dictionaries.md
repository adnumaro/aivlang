# Dictionaries

In this guide we find values by a key. A dictionary lives in a module, and a program has to ask for it, so we also create our first project.

## A project

So far every program was a single file, and `bin/aivk single` let it print and nothing more. A dictionary is part of a module, [aiv/dict](aiv-dict.md), and a program can use a module only if its project allows it.

This command creates a project in a new folder:

```sh
bin/aivk new shop
```

The source goes in `shop/src/main.aivl`. A *form* says what the program may use, and only the Kit writes one, with the command `aivk form`. We run it in the folder `shop` and add `aiv/dict` to the imports:

```forms
aivk form modules/main exports=main imports=aiv/console,aiv/dict grants=Print
```

`modules/main` is the form of the module `main`, where the program starts. `exports` lists the functions that others can use, `imports` the modules that `main` may use, and `grants` what it may do. Printing needs both the module `aiv/console` and the grant `Print`. The file with extension `.aivl` has no import lines.

From here on, when a guide shows `aivk form` commands, they apply to the programs below them. Run a project with `bin/aivk run shop`.

## Finding a value by its key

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
  first = dict.insert(dict.new, "B7", "Ada")
  second = dict.insert(first, "B8", "Bo")
  dict.size(first), dict.size(second) |> f"$0:d, then $1:d" print
```

```output
1, then 2
```

A second insert with the same key replaces the value in the new dictionary. Keys and values can have any type, but all the keys have the same one, and so do all the values.

We can fill a dictionary from a list with [`fold`](going-through-a-list.md#one-result-from-a-list). The first result is an empty dictionary, and each word gives a new one:

```aiv
main!Print = fold(["tea", "rum", "tea", "tea"], dict.new, count) |> label print
count totals word = dict.insert(totals, word, seen(totals, word) + 1)
seen totals word = case dict.get(totals, word)
  Ok(n) -> n
  Error(_) -> 0
label totals =
  tea = seen(totals, "tea")
  rum = seen(totals, "rum")
  f"tea $tea:d, rum $rum:d"
```

```output
tea 3, rum 1
```

There is no function that lists the keys of a dictionary. If you need them, keep them in a list as well.
