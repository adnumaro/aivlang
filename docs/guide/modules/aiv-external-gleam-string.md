# aiv/external/gleam_string

@kit packages

Two operations on strings that need the tables of Unicode.

They come from the Gleam package `gleam_stdlib`, and the guide on [Gleam and Elixir packages](gleam-and-elixir-packages.md) explains how to install it. Both return `Ok` with the new string. The result is `Error(Nil)` if the string has more than 16,384 bytes, or if the package fails or takes longer than a second. For measuring and trimming there is [aiv/text](aiv-text.md), which needs no package.

```toml
entry = "main"

[modules.main]
exports = ["main"]
imports = ["aiv/console", "aiv/external/gleam_string"]
grants = ["External", "Print"]

[external]
policy = "skip"
```

```aiv
main!External,Print =
  let loud = "straße" |> gleam_string.uppercase show
  let back = "Zoé" |> gleam_string.reverse show
  print(loud <> " " <> back)
show result = case result
  Ok(text) -> text
  Error(Nil) -> "failed"
```

```output
STRASSE éoZ
```

## Functions

### reverse

Writes the string backwards.

A letter and its accent stay together, also when they are two code points.

### uppercase

Writes the string in capital letters.

The result can be longer than the original, as with `ß`, which becomes `SS`.
