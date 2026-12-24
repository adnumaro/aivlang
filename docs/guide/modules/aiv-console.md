# aiv/console

Write to the console.

To print, a module needs three things: this import, the grant `Print` and the effect `Print` in the function.

```toml
entry = "main"

[modules.main]
exports = ["main"]
imports = ["aiv/console"]
grants = ["Print"]
```

```aiv
main!Print = print("Hello")
```

```output
Hello
```

You write `print` without the name of the module. Because it means the same everywhere, no function, parameter or value can have that name:

```aiv
main!Print = print("Hello")
label print = "Page " <> print
```

```output
P007 · print means the same in every module. Choose another name here.
```

A program of one file that you run with `bin/aivk single` has this import and the grant already.

## Functions

### print

Writes a string and a line break, and returns the string.

It takes a `String`. Write any other value with [a template](strings-and-templates.md#templates). Because it returns the string, it can stand in the middle of a chain:

```aiv
main!Print = "Lima" |> print label print
label town = "To " <> town
```

```output
Lima
To Lima
```
