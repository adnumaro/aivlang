# Repairing a project

In this guide we correct a program with the help of the Kit. Some mistakes have only one possible correction, and the Kit can apply it. For the others it says what it found and leaves the choice to you.

```toml
entry = "main"

[modules.main]
exports = ["main"]
imports = ["aiv/console", "price"]
grants = ["Print"]

[modules.price]
exports = ["total"]
```

```aiv price
total seats member =
  let price = seats * 8
  member && seats > 2 -> disocunt(price)
  _ -> price
discount price = price - 5
```

```aiv main
main!Print = 3, True |> price.total label print
label total = f"$total:d euros"
```

## Looking first

`aivk repair` checks the project and proposes corrections. It does not change anything yet:

```run
aivk repair shop
```

```output
{"base":"…","diagnostics":[
  {"actions":[{"action":"repair","class":"name",
    "edits":[{"file":"src/price.aivl","from":"disocunt","start":70,"to":"discount"}],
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
  let price = seats * 8
  member && seats > 2 -> discount(price)
  _ -> amount
discount price = price - 5
```

```run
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

The Kit never repairs `aiv.toml` either. If a function needs a permission that the module does not have, the answer names the entry that is missing, and a person decides whether to add it.

A repair makes the program compile. It does not make it right. The Kit compares letters and types, so read the change before you apply it.

## Leaving a hole

A program does not have to be complete to be checked. Write `?` where something is missing:

```aiv price
total seats member =
  let price = seats * 8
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
  let price = seats * 8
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
  let price = seats * 8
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
