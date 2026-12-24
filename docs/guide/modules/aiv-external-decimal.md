# aiv/external/decimal

@kit packages

Add decimal numbers exactly.

A `Float` cannot hold `0.1` exactly, and a sum of prices shows it sooner or later. This module works with numbers written as strings. It uses the Elixir package `decimal`, and the guide on [Gleam and Elixir packages](gleam-and-elixir-packages.md) explains how to install it.

```toml
entry = "main"

[modules.main]
exports = ["main"]
imports = ["aiv/console", "aiv/external/decimal"]
grants = ["External", "Print"]

[external]
policy = "skip"
```

```aiv
main!External,Print = "0.1", "0.2" |> decimal.add show print
show result = case result
  Ok(sum) -> sum
  Error(Nil) -> "not a number"
```

```output
0.3
```

For money you can often do without it. Count cents with `Int`.

## Functions

### add

Adds two decimal numbers.

A number has digits and can have a sign and a point, as in `-12.50`. If one of the strings is something else, or has more than 34 characters, the result is `Error(Nil)`.
