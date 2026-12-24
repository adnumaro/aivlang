# Use a Gleam or Elixir package

> **Frozen at 0.3.0-dev.15.** This chapter describes that version and gets no more changes. For the current version read [Gleam and Elixir packages](../guide/pages/gleam-and-elixir-packages.md).

See the [offline adapter example](Aiv-tour.html#tour-adapters) for the full program, its three signatures and the captured console output.

An Aiv program can call selected functions from two Hex packages on BEAM. The compiler knows their Aiv signatures, requires an explicit effect and checks the published advisory status of the pinned releases by default. Application code never supplies a foreign symbol, a download URL or a BEAM file. This preview supports console entries. A protected vote must remain pure.

## Prepare a project

Keep one trusted Kit on the build machine. An application can live outside the Aiv checkout. Copy the `aivk` executable to its own directory on a compatible host before preparing any projects. Keep the directory writable only by the operator. With a source checkout, `just kit` builds that executable alone. Use `just build` when you also need the separate `aivc` transition compiler. For the [ARM64 experiment](arm64.md), `just native-kit` builds a separate executable without service support.

```sh
aivk new workshop --web
aivk prepare workshop --plan
aivk prepare workshop
aivk dev workshop
```

The plan lists a [Kit profile](workspace.md) in `kit` and the `required` components after the ordinary project checks. It installs nothing. Running `prepare` without `--plan` verifies installed components, stages missing ones beside the Kit and reports which it added in `installed`. Repeat it after changing a dependency or moving to a fresh Kit. A warm run still checks selected files. Concurrent preparations share a lock on the Kit directory while installing a missing component. Use a local filesystem with directory locking. The [release policy](#choose-a-release-policy) can require a network request for advisory metadata in either mode, including for unused authorized imports.

| Checked program | Optional component | Tools for a cold installation |
| --- | --- | --- |
| Ordinary console, JSON worker, or generated reads using the Rust SQL client | None | None |
| Reference to `decimal.add` | `decimal` | Elixir |
| Reference to `gleam_string.reverse` or `gleam_string.uppercase` | `gleam_stdlib` | Gleam |
| [Aiv UI](ssr.md), sealed transactions or protected email | None | None |

For source installation use a POSIX host with OTP. Adapters also need curl, tar, cmp and a SHA-256 tool. The server Kit provides the [embedded PostgreSQL client](../../packages/postgres/README.md). For `workshop` above, the plan selects `server` and both `required` and `installed` are empty. Preparing a project never provisions a database, starts a listener or executes application logic. Local `dev` uses Docker separately.

The compiler considers typed references in all application functions, including helper bodies and operations called outside `main`. A private function still counts even when unreachable. The [installer](../../tools/cli/src/prepare.rs) accepts no project-supplied executable, package name, path or URL. It uses embedded installers and a trusted operator toolchain. Each component is published separately. A failure can leave an earlier verified component installed. An invalid cache blocks reuse. Repair it under operator control or prepare a clean Kit. The file checks cannot authenticate a compromised Kit or toolchain.

Service commands ignore `ERL_LIBS`. The [bundle linker](../../runtime/beam/bundle.escript) checks that imports resolve to modules inside the archive or to OTP.

Choose a new output directory for a deployable [server bundle](bundle.md). Ship the resulting archive to a compatible OTP host. The server needs its own PostgreSQL configuration and credentials. It can start without the compiler or build tools.

## Run the example

From a trusted Kit checkout with [the build tools](../../README.md), install the optional [adapter set](../../packages/adapters/README.md) once. Source installation also needs curl, tar, Gleam and Elixir. The [Linux image](linux.md) carries the installed modules.

```sh
just kit
bin/aivk prepare examples/external
bin/aivk inspect examples/external --json
bin/aivk discover main.main examples/external --all
bin/aivk run examples/external
```

The [program](../../examples/external/src/main.aivl) prints `STRASSE 0.3 cba`. Decimal performs the sum on exact decimal strings. Gleam performs both Unicode operations. Aiv handles the success and error branches.

```aiv
main!External,Print =
  let total = "0.1","0.2" |> decimal.add display
  let label = "straße" |> gleam_string.uppercase display
  let sample = "abc" |> gleam_string.reverse display
  print(f"$label $total $sample")

display result = case result
  Ok(text) -> text
  Error(Nil) -> "invalid"
```

The [manifest](../../examples/external/aiv.toml) authorizes each import and grants the effects. Use `aivk teach --beam` for the compact author card.

```toml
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

Invalid input, a failed call or a timeout produces `Error(Nil)`. The [bridge](../../packages/adapters/aiv_bridge.erl) creates a monitored worker for each call. It limits the time to one second and sets a heap limit. This also keeps the Decimal context local. The worker shares the VM and provides no security isolation from hostile code.

## Choose a release policy

Omit the entire `[external]` section to keep `strict`. An explicit section requires `policy`. Only projects importing approved external modules trigger a lookup. The [policy implementation](../../tools/cli/src/hex_policy.rs) reads the [Hex release service](https://hex.pm/docs/dependency-policies) over HTTPS. It sends fixed package names and exact versions. It does not send source code, project names, credentials or application inputs.

| Policy | Known advisory or retirement | Missing or incomplete metadata |
|---|---|---|
| `strict` | Reject with X104 | Reject with X103 |
| `warn` | Continue, DANGER for advisories and WARNING for retirement | Continue with WARNING and record unknown status |
| `skip` | No query | Continue with WARNING and record skipped status |

Any observed release identity or digest conflict and any undeclared required dependency fail closed. Skipping remote advisory lookup never skips file checks for modules selected for linking. Applications cannot mark an Aiv module as external. Aiv always resolves the call, checks the argument and result types, verifies the effect along the call path and enforces module grants. Calling an unknown function fails even under `skip`.

`aivk check --json` and `aivk inspect --json` include one row per authorized release, including imports without a typed reference. A clear row means Hex returned a complete release record with no listed advisories or retirement at check time. `aivk evidence` records aggregate counts without package names. A skipped or unavailable check remains unverified. A known advisory fails the evidence control even when `warn` allows the executable to build.

## What is trusted

OTP 29 reported three deprecation warnings for legacy `catch` expressions while building gleam_stdlib 0.65.0. These compiler warnings are distinct from Hex release advisories and remain visible during installation. A future OTP upgrade must repeat the adapter checks.

1. A Kit maintainer chooses the [catalog](../../packages/adapters/src/lib.rs), signatures, allowed exports, versions and archive digests. Both releases have zero required Hex dependencies. The [installer](../../packages/adapters/install.sh) verifies each archive before extracting and compiling it. Only a trusted operator installs these packages.
2. The checker validates Aiv code and advisory metadata. A check can succeed on a machine without installed modules. The build separately invokes the [linker](../../packages/adapters/link.escript), which checks the local index, source pins, selected BEAM exports and attribution files. A changed or missing file prevents packaging. Protect the entire Kit and toolchain against replacement, including the local index.
3. The archive embeds only the selected adapters and their required modules and notices. Running the resulting file directly requires compatible OTP. It performs no new advisory lookup. Recheck and rebuild deployed artifacts when a pin or an advisory changes.
4. The policy covers those external Hex releases. It makes no claim about the host OS, OTP, the adapter toolchains, the compiler's own dependencies or undisclosed vulnerabilities. An operator who requires strict builds must protect the reviewed manifest from edits and verify the evidence separately.

Use `just external-check` to exercise online metadata, invalid inputs, damaged files, native compiler errors and the standalone program. The [shared values probe](../../bench/beam/README.md) remains a separate test of VM compatibility. General Hex dependency resolution, Elixir macro expansion, native extensions, callbacks and arbitrary imports remain outside this preview.
