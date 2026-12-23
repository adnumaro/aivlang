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

It takes a value of any type and never changes it. It logs only if the program runs with the variable `AIV_TRACE=1`. The log has the place and one word, which is `ok`, `error` or `value`. The value itself never appears, because it may be private.
