# Run a PostgreSQL service outside the checkout

Build the [task tracker](web.md#run-the-task-tracker) once, then copy one executable to a host with compatible Erlang/OTP. The service runs from any working directory. It needs no Aiv Kit, project sources, Rust, Mix, Elixir CLI, external `ERL_LIBS` or wrapper script.

## Bundle the editor

Run `bin/aivk bundle examples/editor --out build/editor` after building the Kit. The [editor](ssr.md) includes its PostgreSQL implementation inside the generated service. The linker packages only Aiv modules, rejects Elixir imports and checks the archive with OTP. No Mix installation or driver directory is needed. The remaining instructions describe the task tracker profile.

## Build on a trusted machine

From the checkout, prepare the [locked driver](../../packages/postgres/mix.lock) and make its compiled libraries available to the Kit. An installed Kit with its own driver paths can skip the checkout setup.

```sh
just kit
bin/aivk prepare examples/tasks
bin/aivk bundle examples/tasks --out build/task-service
```

Choose a **new directory** under a trusted parent. An existing output, including a symbolic link, is refused. The [command](../../tools/cli/src/bundle.rs) checks the source project, compiles in a fresh directory, links the driver and runs a credential-free startup check with `ERL_LIBS` removed. A failed check leaves no executable at the destination.

The only output is `app.escript`, an OTP archive of compiled modules and application descriptors. The [linker](../../runtime/beam/bundle.escript) selects Postgrex, DBConnection, Decimal, Jason, Telemetry and the Elixir and Logger runtime modules. Use trusted, absolute library paths on the builder. Version and module checks cannot authenticate a modified toolchain.

The archive includes the compiled contract, role, key identifier and key **variable name**. The command never copies a project directory, old build products, local profiles, credentials or identity files. Keep secrets out of application literals and dependency sources. Debug information is stripped from dependencies, but compiler-generated literals can still contain build paths.

## Check and run the copy

Copy `app.escript` to a separate directory, preserving execute permission. Use a clean service environment with OTP's `escript` on `PATH` and no custom VM startup flags or library paths. Test the copy before providing credentials.

```sh
./app.escript --check
```

`OK` confirms that the packaged entry loads and Postgrex starts under the target OTP. The check opens no database connection or listener. Match the builder's OTP release and available crypto providers. Guarded services also use the system executable `/usr/bin/id` to check the identity file owner.

Provision the PostgreSQL role and schema separately with the Kit. For the task tracker, [activate the directory](access.md#activate-a-directory) for namespace `tasks` and audit the installation. Keep the deployment login on the administrator's machine. Supply the service with `AIV_DATABASE_URL` for the restricted service login (also set `AIV_PG_CA_FILE` for [DNS and TLS](transport.md)), `AIV_TASKS_KEY` and the absolute `AIV_IDENTITY_FILE` path to the owner-only file with mode `0600`. Then run the copy.

```sh
./app.escript --postgres tasks --port 9186
```

Plain HTTP stays on loopback. [HTTPS](transport.md) uses the same service permissions and receipts. Omit `--port` for the transaction pipe. A protected email project uses `--protected NAME` instead. The [launcher](../../runtime/beam/aiv_bundle.erl) excludes administrative commands and file ledgers. Projects with separate infrastructure plans require their original host.

## Verification

Run `just portable-check` to stream the executable built on your machine into a [Linux OTP container](../../packaging/linux/portable.sh). Only the archive crosses this boundary. The receiver has no Kit, Rust, Mix, Elixir CLI, external driver or network. This command checks startup. The [Linux service test](linux.md#check-a-real-service) also verifies a write, a retry and the resulting ledger.

A separate cross-platform run built the starter on macOS ARM64 under OTP 29.0.6 and served the same archive on Linux ARM64 under OTP 29.2. Seven HTTP checks covered an unauthenticated read, a denied member write, two identical owner writes, both views and an estimate. PostgreSQL 19 recorded one revision. The first deep audit on the administrator machine failed with P404 until the operator supplied the driver path. The Kit now also discovers an installed driver beside its executable for administration. This one pairing does not establish compatibility across OTP releases.

Run the [archive tests](../../tools/cli/tests/bundle.rs) after installing the Kit driver.

```sh
cargo test --locked --test bundle -- --include-ignored
```

The relocation test deletes the source fixture and starts the copy without external library paths. It inspects the archive for unexpected files and synthetic secret values. The remaining tests check unsuitable entries, existing paths and an incomplete driver.

A separate local exercise used OTP 29, Postgrex 0.23.1 and a disposable PostgreSQL 19 cluster. The copied task executable ran outside the checkout with only OTP and system tools on `PATH`. Eight identical HTTP writes returned version 1. SQL showed one stored revision, the member read omitted private notes and the estimate returned three days. This exercise used a single macOS host.
