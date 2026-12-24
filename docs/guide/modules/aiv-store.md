# aiv/store

Keep strings in memory while a program runs.

This store is for examples and small programs. It starts empty, belongs to a single run and disappears at the end.

```toml
entry = "main"

[modules.main]
exports = ["main"]
imports = ["aiv/console", "aiv/store"]
grants = ["Print", "Read", "Write"]
```

```aiv
main!Print,Read,Write =
  let _ = store.put("title", "Map")
  "title" |> store.get show print
show result = case result
  Ok(text) -> text
  Error(Nil) -> "nothing"
```

```output
Map
```

A module with these grants can read and write every key. If a program keeps several kinds of data, give each one a store of its own with [aiv/store/NAME](aiv-store-name.md).

## Functions

### get

Looks for the string stored under a key.

The result is `Ok` with the string, or `Error(Nil)` if there is none.

### put

Stores a string under a key.

A second string under the same key takes the place of the first one.
