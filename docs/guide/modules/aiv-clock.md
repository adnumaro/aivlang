# aiv/clock

Read the current time.

```toml
entry = "main"

[modules.main]
exports = ["main"]
imports = ["aiv/console", "aiv/clock"]
grants = ["Clock", "Print"]
```

```aiv
main!Clock,Print = clock.now() |> label print
label now =
  now > 1_700_000_000 -> "It is later than 2023"
  _ -> "It is 2023 or before"
```

```output
It is later than 2023
```

Read the clock in one place and pass the time to the functions that need it. They stay pure, and you can test them with any time.

## Functions

### now

Returns the seconds since the start of 1970, in UTC.

It has an effect, so it keeps its parentheses. Two calls in the same second return the same number.
