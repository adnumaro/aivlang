# Gleam and Elixir packages

@kit packages

In this guide a program uses functions that somebody wrote in another language. Aiv runs on the same virtual machine as Erlang, Elixir and Gleam, but a program cannot load just any package.

## Why not every package

Aiv knows what each function may do because it follows every call. It cannot do that with code from another language. So the Kit brings adapters for a few functions, with their types, their effect and a fixed version of the package:

| Module | Functions | Package |
|---|---|---|
| [aiv/external/decimal](aiv-external-decimal.md) | `add` | `decimal`, written in Elixir |
| [aiv/external/gleam_string](aiv-external-gleam-string.md) | `reverse`, `uppercase` | `gleam_stdlib`, written in Gleam |

There is no way to add another one from a project. They work in console programs and not in services.

## Installing the packages

The packages are not part of the Kit. When a project uses one of these modules, this command installs its package next to `aivk`:

```sh
aivk prepare shop
```

It downloads the fixed version, compares it with a checksum and compiles it. For that it needs Elixir for `decimal` and Gleam for `gleam_stdlib`. With `--plan` it only says what is missing.

## Using them

A module needs the import and the grant `External`, and the function names the effect:

```toml
entry = "main"

[modules.main]
exports = ["main"]
imports = ["aiv/console", "aiv/external/decimal", "aiv/external/gleam_string"]
grants = ["External", "Print"]

[external]
policy = "skip"
```

```aiv main
main!External,Print =
  let total = "0.1", "0.2" |> decimal.add show
  let street = "straße" |> gleam_string.uppercase show
  let wrong = "one", "0.2" |> decimal.add show
  print(f"$total / $street / $wrong")
show result = case result
  Ok(text) -> text
  Error(Nil) -> "not a number"
```

```run
aivk run shop
```

```output
WARNING decimal@3.2.1 Hex advisory check skipped. Release unverified.
WARNING gleam_stdlib@0.65.0 Hex advisory check skipped. Release unverified.
0.3 / STRASSE / not a number
```

`0.1` and `0.2` make exactly `0.3`, because `decimal` does not work with floats. Every function returns a `Result`, so a failure in the package reaches the program as `Error(Nil)`.

The two warnings are about the last lines of `aiv.toml`, which we explain in the next section.

## Published warnings

Somebody may find a security problem in a package after we have fixed its version. Before it checks or builds a program, the Kit asks Hex, where the packages are published, whether there is a warning. `policy` says what to do:

| Policy | If there is a warning | If Hex does not answer |
|---|---|---|
| `strict`, unless you choose another | stops | stops |
| `warn` | goes on, and says so | goes on, and says so |
| `skip` | does not ask | does not ask |

We used `skip` in this guide so that the example works without a connection. The Kit sends Hex the names and versions of the packages, and nothing about your project.

@checks just external-check, just tour-adapters-check, tools/cli/tests/external.rs
