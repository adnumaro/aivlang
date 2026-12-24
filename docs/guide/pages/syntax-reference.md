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
- There are no comments and no import lines.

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

A function of another module carries the last part of the module's name, as in `order.total` for the module `shop/order`. Types and alternatives stand alone, unless two modules declare the same one.

## Words you cannot use as names

`as`, `assert`, `case`, `const`, `fn`, `if`, `import`, `let`, `opaque`, `panic`, `pub`, `todo`, `type` and `use` are reserved. `print` and `trace` mean the same in every module, so they cannot be names either.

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

## Literals

| Type | Examples |
|---|---|
| `Int` | `42`, `-7`, `1_000_000`, `0xff`, `0o17`, `0b101` |
| `Float` | `2.5`, `-0.1`, `2.5e3` |
| `Bool` | `True`, `False` |
| `String` | `"Ada"`, `"two\nlines"`, `"\u{41}"` |
| `Nil` | `Nil` |
| `List` | `[]`, `[1, 2]`, `[0, ..rest]` |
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
| `aiv.toml` | the modules of the program and what each one may do |
| `src/NAME.aivl` | the module `NAME` |

A program of a single file needs no `aiv.toml` if you run it with `bin/aivk single`.
