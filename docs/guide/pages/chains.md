# Chains

In this guide we pass a value through several functions, one after the other.

## Two or more calls in a row

Suppose we want to add a label to a town, put it in a frame and print it. Our first idea may be to put each call inside the next one:

```aiv
main!Print = print(frame(label("Lima")))
label town = "To " <> town
frame line = "[" <> line <> "]"
```

```output
[To Lima]
```

```built
main!Print = "Lima" |> label frame print
label town = "To " <> town
frame line = "[" <> line <> "]"
```

It works, and `aivk build` writes it in the form that Aiv has for this: a *chain*. It starts with the value, then `|>`, and then the functions in the order in which they run.

We read it from left to right: take `"Lima"`, label it, frame it and print it. The sign `|>` appears once. After it, spaces separate the functions, and each one receives the result of the one before.

A chain is for two or more functions. A single one is an ordinary call:

```aiv
main!Print = "Hello" |> print
```

```output
Hello
```

```built
main!Print = print("Hello")
```

There is one exception. A row that builds an element of a page from several parts, or calls a function of yours that takes parts last, has the list first, as in `[title, tasks] |> html.section`. The guide on [HTML pages](html-pages.md#a-name-for-each-part) shows it.

## Several values at the start

If the first function takes more than one value, we write them all before the `|>`, with commas between them:

```aiv
main!Print = "Lima", "B2" |> board frame print
board town gate = town <> " at " <> gate
frame line = "[" <> line <> "]"
```

```output
[Lima at B2]
```

## More values later on

A later function can need values besides the result it receives. They go in parentheses, and the result comes first:

```aiv
main!Print = "Lima" |> label wrap("<", ">") print
label town = "To " <> town
wrap line left right = left <> line <> right
```

```output
<To Lima>
```

Here `wrap` receives `"To Lima"` as its `line`. Inside these parentheses you can write names, numbers, strings, `True` and `False`. Calculate anything longer before the chain, and give it a name.

## Building a value inside a chain

A name that builds a value from a single part works like a function, so it can take part in a chain. Here that name is `Held`. The next guides explain the [`case`](decision-rows-and-case.md#case) and the [type](declaring-types.md) of this example:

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

A template can take part too, in the first place after the `|>`. The values before it have no names, so `$0` is the first one, `$1` the second, and so on:

```aiv
main!Print = "Lima", 4 |> f"$0 leaves from gate $1:d" print
```

```output
Lima leaves from gate 4
```

## Printing on the way

`print` gives back the string that it prints. That lets us print a result and keep it, in one line:

```aiv
main!Print =
  line = "Lima" |> label print
  print(line <> "!")
label town = "To " <> town
```

```output
To Lima
To Lima!
```

## When not to use one

A chain takes a whole result. Inside a larger expression, write ordinary calls:

```aiv
main!Print = print(label("Lima") <> " or " <> label("Quito"))
label town = "To " <> town
```

```output
To Lima or To Quito
```

Behind `case` stands one value or a call, and no chain. The message is about the arrow of the first row, and its cause is the line above:

```aiv
main!Print = "Lima" |> sign print
sign town = case town |> label frame
  "[To Lima]" -> "Gate 4"
  _ -> "No bus"
label town = "To " <> town
frame line = "[" <> line <> "]"
```

```output
P003 · -> cannot stand here.
```

Give the `case` a function of its own, and let the chain end with it:

```aiv
main!Print = "Lima" |> sign print
sign town = town |> label frame gate
gate line = case line
  "[To Lima]" -> "Gate 4"
  _ -> "No bus"
label town = "To " <> town
frame line = "[" <> line <> "]"
```

```output
Gate 4
```

You do not have to remember when to use which. If a chain is the right form, `aivk build` writes the chain, as it did at the start of this page. If a call is the right form, it writes the call.

Next we look at how a function chooses between several results.
