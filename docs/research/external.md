# Use a Gleam or Elixir package

An Aiv program can call selected functions from two Hex packages on BEAM. The compiler knows their Aiv signatures, requires an explicit effect and checks the published advisory status of the pinned releases by default. Application code never supplies a foreign symbol, a download URL or a BEAM file. This preview supports edition 4 console entries. A protected vote must remain pure.

## Run the example

From a trusted Kit checkout with [the build tools](../../README.md), install the optional [adapter set](../../runtime/beam/README.md) once. Source installation also needs curl, tar, Gleam and Elixir. The [Linux image](linux.md) carries the installed modules.

```sh
just build beam-libs
bin/aivk inspect examples/external --json
bin/aivk discover main.main examples/external --all
bin/aivk run examples/external
```

The [program](../../examples/external/src/main.aivl) prints `STRASSE 0.3 cba`. Decimal performs the sum on exact decimal strings. Gleam performs both Unicode operations. Aiv handles the success and error branches.

```aiv
main!External,Print =
  let total = display(decimal.add("0.1","0.2"))
  let label = display(gleam_string.uppercase("straße"))
  let sample = display(gleam_string.reverse("abc"))
  ~p"$label $total $sample"

display result = case result
  Ok(text) -> text
  Error(Nil) -> "invalid"
```

The [manifest](../../examples/external/aiv.toml) authorizes each import and grants the effects. Use `aivk teach --beam` for the compact author card.

```toml
edition = 4
entry = "main"

[external]
policy = "strict"

[modules.main]
imports = ["aiv/console", "aiv/external/decimal", "aiv/external/gleam_string"]
exports = ["main"]
grants = ["External", "Print"]
```

| Operation | Origin | Accepted input | Result |
|---|---|---|---|
| `decimal.add` | [Elixir Decimal 3.2.1](https://hex.pm/api/packages/decimal/releases/3.2.1) | Two strings of at most 34 bytes each, optional sign, digits, optional decimal fraction, no exponent | `Result(String, Nil)` |
| `gleam_string.uppercase` | [Gleam standard library 0.65.0](https://hex.pm/api/packages/gleam_stdlib/releases/0.65.0) | One UTF-8 string of at most 16 KiB | `Result(String, Nil)` |
| `gleam_string.reverse` | Same release | Same limit, reverses grapheme clusters | `Result(String, Nil)` |

Invalid input, a failed call or a timeout produces `Error(Nil)`. The [bridge](../../runtime/beam/aiv_bridge.erl) creates a monitored worker for each call. It limits the time to one second and sets a heap limit. This also keeps the Decimal context local. The worker shares the VM and provides no security isolation from hostile code.

## Choose a release policy

Omit the entire `[external]` section to keep `strict`. An explicit section requires `policy`. Only projects importing approved external modules trigger a lookup. The [policy implementation](../../src/hex_policy.rs) reads the [Hex release service](https://hex.pm/docs/dependency-policies) over HTTPS. It sends fixed package names and exact versions. It does not send source code, project names, credentials or application inputs.

| Policy | Known advisory or retirement | Missing or incomplete metadata |
|---|---|---|
| `strict` | Reject with X104 | Reject with X103 |
| `warn` | Continue, DANGER for advisories and WARNING for retirement | Continue with WARNING and record unknown status |
| `skip` | No query | Continue with WARNING and record skipped status |

Any observed release identity or digest conflict and any undeclared required dependency fail closed. Skipping remote advisory lookup never skips installed module checks. Applications cannot mark an Aiv module as external. Aiv always resolves the call, checks the argument and result types, verifies the effect along the call path and enforces module grants. Calling an unknown function fails even under `skip`.

`aivk check --json` and `aivk inspect --json` include one row per selected release. A clear row means Hex returned a complete release record with no listed advisories or retirement at check time. `aivk evidence` records aggregate counts without package names. A skipped or unavailable check remains unverified. A known advisory fails the evidence control even when `warn` allows the executable to build.

## What is trusted

OTP 29 reported three deprecation warnings for legacy `catch` expressions while building gleam_stdlib 0.65.0. These compiler warnings are distinct from Hex release advisories and remain visible during installation. A future OTP upgrade must repeat the adapter checks.

1. A Kit maintainer chooses the [catalog](../../src/external.rs), signatures, allowed exports, versions and archive digests. Both releases have zero required Hex dependencies. The [installer](../../runtime/beam/install.sh) verifies each archive before extracting and compiling it. Only a trusted operator installs these packages.
2. The checker validates Aiv code and advisory metadata. A check can succeed on a machine without installed modules. The build separately invokes the [linker](../../runtime/beam/link.escript), which checks the local index, source pins, selected BEAM exports and attribution files. A changed or missing file prevents packaging. Protect the entire Kit and toolchain against replacement, including the local index.
3. The archive embeds only the selected adapters and their required modules and notices. Running the resulting file directly requires compatible OTP. It performs no new advisory lookup. Recheck and rebuild deployed artifacts when a pin or an advisory changes.
4. The policy covers those external Hex releases. It makes no claim about the host OS, OTP, the Elixir toolchain, Postgrex, the compiler's own dependencies or undisclosed vulnerabilities. An operator who requires strict builds must protect the reviewed manifest from edits and verify the evidence separately.

Use `just external-check` to exercise online metadata, invalid inputs, damaged files, native compiler errors and the standalone program. The [shared values probe](../../bench/beam/README.md) remains a separate test of VM compatibility. General Hex dependency resolution, Elixir macro expansion, native extensions, callbacks and arbitrary imports remain outside this preview.
