# Syntax reference

This page collects the rules about how to write Aiv: lines, names, literals and words that you cannot use. [Kernel forms](kernel-forms.md) describes each form of the language.

`bin/aivk teach --syntax` prints a summary that fits on one screen, for the version that you have.

## Lines and spaces

- A definition starts in the first column.
- If the result is a single expression, it stays on the line of the `=`, however long it is.
- Lines that name a value, decision rows and the rows of a `case` go two spaces in. Steps below an arrow go two more.
- A declaration of a type can continue on the next line, two spaces in.
- Empty lines and spaces around operators do not change anything.
- A string has to end on the line on which it starts. Write `\n` for a line break.
- There are no comments and no import lines. `aivk build` takes them away.

The Kit usually knows where a line goes, so `aivk build` joins an expression that somebody cut in two:

```aiv
main!Print = print("Hello " <>
  "Ada")
```

```output
Hello Ada
```

```built
main!Print = print("Hello " <> "Ada")
```

With a `case` inside another one, or beside a name for a value, only the spaces say which row belongs where. There the lines have to be right.

## Names

| Name of | Looks like | Example |
|---|---|---|
| a function, value, parameter or field | lowercase letters, digits and `_`, starting with a letter | `total_price` |
| a type or an alternative | starts with a capital letter | `Order` |
| a module | the path of its file under `src`, without the extension | `shop/order` |
| something you do not use | starts with `_` | `_rest` |

A name can have at most 240 characters. In a type or an alternative, each capital letter after the first counts twice.

Aiv suggests the right name when it can:

```aiv
main!Print = print(totalPrice)
totalPrice = "30 euros"
```

```output
T001 · Invalid function name
  This is not a valid function name
  Function names start with a lowercase letter and contain a-z, 0-9, or _.
  Try: total_price
```

A function of another module carries the last part of the module's name, as in `order.total` for the module `shop/order`. Types and alternatives stand alone, unless two modules declare the same one. Those of [a store](aiv-store-name.md) always carry its name, as in `task.Key`.

## Words you cannot use as names

`as`, `assert`, `case`, `const`, `fn`, `if`, `import`, `let`, `opaque`, `panic`, `pub`, `todo`, `type` and `use` are reserved. `print`, `trace`, `map`, `filter`, `all`, `any`, `find` and `fold` mean the same in every module, so no function or value can have one of these names. A parameter or a field can.

Only `as`, `case`, `if` and `panic` have a meaning in Aiv. The others come from other languages. If you write a function as you would there, the Kit understands it and `aivk build` writes it as here:

```aiv
main!Print = print(greet("Ada") <> "!")
fn greet(name) { "Hi " <> name }
```

```output
Hi Ada!
```

```built
main!Print = print(greet("Ada") <> "!")
greet name = "Hi " <> name
```

## Forms of other languages

The Kit also understands these forms, because each one can mean only one thing. A name that the module gives to something else, such as a parameter called `and`, stays a name.

| You write | `aivk build` leaves |
|---|---|
| `a and b`, `a or b`, `not a` | `a && b`, `a || b`, `!a` |
| `true`, `FALSE` | `True`, `False` |
| `n = 1 -> "one"`, `n === 1`, `n !== 1` | `n == 1 -> "one"`, `n == 1`, `n != 1` |
| `n rem 3` | `n % 3` |
| `if n > 1 then "a" else "b"`, `n > 1 ? "a" : "b"` | two rows |
| `if n > 1 { return "a" }` with more lines below it | a row for `n > 1`, and a row `_` with the rest |
| `match n { ... }`, `switch n { ... }`, `match n with` | `case n` with its rows |
| `[] -> 0` and `[x, ..rest] -> x` below `f names =`, without a `case` | `f names = case names` with its rows |
| conditions below the arrow of another row | a `case` on each condition, with `True` and `False` |
| `1 || 2 ->` and `m when m > 4 ->` in a `case` | `1 | 2 ->` and `m if m > 4 ->` |
| `return line` where the function ends, also in a branch | `line` |
| `[x | rest]`, `[x, ...rest]` | `[x, ..rest]` |
| `["Ada"] ++ names`, `names ++ ["Ada"]`, `list.append(names, more)` | `["Ada", ..names]`, `[..names, "Ada"]`, `[..names, ..more]` |
| `Order { id: "a", total: 3 }` | `Order(id: "a", total: 3)` |
| `Error "missing"`, `Err("missing")` | `Error("missing")` |
| `Stage::Paid`, `store::find(x)` | `Paid`, `store.find(x)` |
| `req@rows([])` for a list in JSON | `json.items(req@rows)` |
| `("a", 1)` | `#("a", 1)` |
| `f"To ${town}"` | `f"To $town"` |
| `f"${seat}s"` | `f"$seat" <> "s"` |
| `List<String>`, `[String]` and `Boolean` as a type | `List(String)`, `Bool` |
| `board(town: "Lima", gate: "B2")`, in the order of the parameters | `board("Lima", "B2")` |
| `map(names, fn(x) { greet(x, 2) })`, also as `x => greet(x, 2)` | `map(names, greet(2))` |
| `map(names, (x, i) => line(x, i))` | `map(names, line(#))` |
| `names.map(greet)`, `list.map(names, greet)` | `map(names, greet)` |

Here are some of them together:

```aiv
main!Print = 7, false |> status print
status minutes late =
  if late or not minutes = 7 then
    "Wait"
  else
    return_to("gate")
return_to place = "Go to the " <> place // by name
```

```output
Go to the gate
```

```built
main!Print = 7, False |> status print
status minutes late =
  late || !(minutes == 7) -> "Wait"
  _ -> return_to("gate")
return_to place = "Go to the " <> place
```

Other forms stay refused. Most of them can mean two things. `n mod 3` and `n div 3` round a negative number in different ways, depending on the language. `a & b` can join conditions or bits. In `n // 2` and `n // count` the end of the line can be a comment or a division. In `f"/orders/{id}"` the braces can be text or the value of `id`, and so can the braces after two dollars in `f"$${price}"`. An `if` with neither an `else` nor a `return` does not say what the other result is. A `return` inside the value of a name, as in `total = if n > 1 { return 0 } else { n }`, would skip the lines below it, and Aiv has no way to leave a function early from there.

## Literals

| Type | Examples |
|---|---|
| `Int` | `42`, `-7`, `1_000_000`, `0xff`, `0o17`, `0b101` |
| `Float` | `2.5`, `-0.1`, `2.5e3` |
| `Bool` | `True`, `False` |
| `String` | `"Ada"`, `"two\nlines"`, `"\u{41}"` |
| `Nil` | `Nil` |
| `List` | `[]`, `[1, 2]`, `[0, ..rest]`, `[..first, 0, ..second]` |
| tuple | `#("Lima", 4)` |
| `BitArray` | `<<1, 2>>`, `<<"Ada":utf8>>` |

```values
0o17 == 15
2.5e3 == 2500.0
<<"A":utf8>> == <<65>>
```

Inside a string, `\"` is a quote, `\\` a backslash, `\n` a line break, `\r` a carriage return, `\t` a tab and `\u{...}` a character by its number.

## Files of a project

| File | Holds |
|---|---|
| `aiv.toml` | the module in which the program starts and other [settings](aiv-toml.md) |
| `src/NAME.aivl` | the module `NAME` |
| `contracts/modules/NAME.aivf` | what the module `NAME` may use and do. Only the Kit writes it, with `aivk form` |

A program of a single file needs only that file if you run it with `bin/aivk single`.
