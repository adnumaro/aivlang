# aiv/observe

Follow a program while it runs.

```toml
entry = "main"

[modules.main]
exports = ["main"]
imports = ["aiv/console", "aiv/observe"]
grants = ["Print", "Trace"]
```

```aiv
main!Print,Trace = "Lima" |> label trace print
label town = "To " <> town
```

```output
To Lima
```

Like `print`, you write `trace` without the name of the module, and no other name can be the same.

## Functions

### trace

Returns the value that it receives, and can log that the program went through this place.

It takes a value of any type and never changes it. It logs only if the program runs with the variable `AIV_TRACE=1`. The log is a line of JSON in the standard error output. In it, `site` is the function and the position of the call in its file, such as `main.main@29`. `shape` is `ok` or `error` for a `Result`, and `value` for anything else. The value itself never appears, because it may be private.
