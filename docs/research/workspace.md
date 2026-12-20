# Workspace and packages

An application owns its manifest and Aiv sources. It can live outside the compiler checkout. The operator chooses a trusted Kit for the build machine. A deployed [service bundle](bundle.md) only needs a compatible OTP installation, its configured database and operator inputs.

## Select a Kit

From a trusted source checkout with the [build prerequisites](../../README.md#build-and-run), choose a **new** directory under an existing, operator-controlled parent. Keep it outside the application. For example, prepare two independent Kits and run the first application.

```sh
just kit-for examples/hello /tmp/aiv-hello-kit
/tmp/aiv-hello-kit/bin/aivk run examples/hello
just kit-for examples/tasks /tmp/aiv-tasks-kit
/tmp/aiv-tasks-kit/bin/aivk prepare examples/tasks --plan
```

[Kit selection](../../packaging/kit.sh) starts with the console compiler. It checks the program, selects the requested profile, verifies the plan with that executable and prepares a fresh installation. It clears `ERL_LIBS` to keep the result self-contained. Keep the application fixed during preparation. A failed operation may leave an empty destination. Reuse an existing compatible Kit with [prepare](external.md#prepare-a-project). A shared Kit retains previously installed components. Use a fresh destination for a minimal inventory.

| Checked program | Kit | Additional installation |
|---|---|---|
| [Hello](../../examples/hello/aiv.toml) or a [worker](../../examples/worker/aiv.toml) | Console | None |
| [Infrastructure](../../examples/entities/aiv.toml) using the Rust database client | Server | None |
| [Transaction service](../../examples/tasks/aiv.toml) | Server | Locked PostgreSQL driver and its runtime dependencies |
| Typed references to external functions | As above | Only the referenced adapters, including references in helper bodies |

`aivk prepare PROJECT --plan` reports `kit` and `required`. A console Kit can plan a service. Preparing it requires a server Kit and otherwise stops with X107 before installing anything. Strict advisory policy can still request Hex metadata during checking. The operator's machine needs the corresponding [build tools](external.md#prepare-a-project) for a cold installation. Application code supplies no download URL or installer.

`just console-kit` builds `bin/console/aivk` without the server feature. `just kit` builds the service-capable `bin/aivk`. `just build` also installs `aivc`. The [Linux targets](linux.md#choose-an-image) separate these distributions. Building the compiler from source uses the workspace checkout, a shared lockfile and a Rust cache. Application developers with a matching binary and OTP need none of those inputs. The repository does not run a binary registry or an automatic installer for missing compiler profiles.

For the [freestanding ARM64 experiment](arm64.md), opt in with `just native-kit`. This builds `bin/native/aivk` without the server dependencies. `just kit-for` selects only the console and server Kits. Both reject Machine imports and grants. Use `bin/native/aivk prepare examples/arm64 --plan` to see the `native` profile and its empty installation list. Neither building this Kit nor preparing the [inference example](../../examples/qwen/README.md) fetches a model.

## Develop a component

The [root manifest](../../Cargo.toml) is a virtual workspace. Its default member is the CLI. Select a package with `cargo test --locked -p NAME`. Use `just test` for the whole workspace with a disposable PostgreSQL cluster.

| Project | Responsibility |
|---|---|
| [compiler/frontend](../../compiler/frontend/Cargo.toml) | Lower Aiv expressions with original source offsets |
| [compiler/core](../../compiler/core/Cargo.toml) | Parser, types, inference and compiler internals with [upstream attribution](../../compiler/README.md) |
| [compiler/transition](../../compiler/transition/Cargo.toml) | Checked transition plans, shared diagnostics and standalone transition tooling |
| [backends/beam](../../backends/beam/Cargo.toml) | Erlang generation support |
| [backends/native](../../backends/native/Cargo.toml) | Optional ARM64 encoder, instruction layout and static ELF writer |
| [runtime/beam](../../runtime/beam/Cargo.toml) | OTP invocation, workers and execution templates |
| [runtime/native](../../runtime/native/mem.aivl) | Freestanding runtime written in Aiv and embedded by the native Kit |
| [packages/core](../../packages/core/Cargo.toml), [collections](../../packages/collections/Cargo.toml) and [json](../../packages/json/Cargo.toml) | Built-in language modules and codecs |
| [packages/adapters](../../packages/adapters/Cargo.toml) | External signatures, pins, linking and installer |
| [packages/http](../../packages/http/Cargo.toml) and [server](../../packages/server/Cargo.toml) | Optional listener, request, transaction and maintenance templates |
| [packages/postgres](../../packages/postgres/Cargo.toml) | Optional Rust client, catalog checks, driver and database exercises |
| [tools/cli](../../tools/cli/Cargo.toml) | Project checks, effect analysis, planning, generation, commands and integration tests |

The [build identity](../../tools/cli/build.rs) includes compiler inputs and the selected `server` and `native` features. Refresh scoped approvals when changing profiles. Keep alternative backends and UI dependencies opt-in as they mature. The independent native target and browser experiments remain outside this release.

## Check the boundary

```sh
cargo tree --locked -p aivlang --edges normal,build --no-default-features
cargo tree --locked -p aivlang --edges normal,build --no-default-features --features native
cargo tree --locked -p aivlang --edges normal,build
just workspace-check
```

The [cross-profile check](../../tests/workspace.sh) inspects all three dependency graphs, moves just the executables and examples to an empty directory, compares console and worker results and tests preparation with an empty tool path. See [measurements and limitations](evidence.md#selecting-optional-components).
