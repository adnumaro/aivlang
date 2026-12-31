# Workspace and packages

The offline tour separates [generated read plans](Aiv-tour.html#tour-native-reads) and the [standalone integer transition](Aiv-tour.html#tour-native). Run `just tour-native-check` to reproduce the last example with the local transition compiler.

An application owns its manifest and Aiv sources. It can live outside the compiler checkout. The operator chooses a trusted Kit for the build machine. A deployed [service bundle](bundle.md) only needs a compatible OTP installation, its configured database and operator inputs.

## Select a Kit

From a trusted source checkout with the [build prerequisites](../../README.md#build-and-run), choose a **new** directory under an existing, operator-controlled parent. Keep it outside the application. For example, prepare two independent Kits and run the first application.

```sh
just kit-for examples/hello /tmp/aiv-hello-kit
/tmp/aiv-hello-kit/bin/aivk run examples/hello
just kit-for examples/arm64 /tmp/aiv-arm64-kit
/tmp/aiv-arm64-kit/bin/aivk build examples/arm64 --target aarch64-linux --freestanding
just kit-for examples/tasks /tmp/aiv-tasks-kit
/tmp/aiv-tasks-kit/bin/aivk prepare examples/tasks --plan
```

[Kit selection](../../packaging/kit.sh) starts with the console compiler. It checks the program, selects the requested profile, verifies the plan with that executable and prepares a fresh installation. It clears `ERL_LIBS` to keep the result self-contained. Keep the application fixed during preparation. A failed operation may leave an empty destination. Reuse an existing compatible Kit with [prepare](external.md#prepare-a-project). A shared Kit retains previously installed components. Use a fresh destination for a minimal inventory.

| Checked program | Kit | Additional installation |
|---|---|---|
| [Hello](../../examples/hello/aiv.toml) or a [worker](../../examples/worker/aiv.toml) | Console | None |
| [Standalone Machine program](../../examples/arm64/aiv.toml) | Native | None. The Kit includes the [Unicode notice](../../runtime/native/UNICODE-LICENSE.txt). |
| [Infrastructure](../../examples/entities/aiv.toml) using the Rust database client | Server | None |
| [Transaction service](../../examples/tasks/aiv.toml), [protected email](../../examples/privacy/aiv.toml) or [documents](documents.md) | Server | None |
| Pure client with an explicit `javascript` target | JavaScript | None |
| Typed references to external functions | As above | Only the referenced adapters, including references in helper bodies |

`aivk prepare PROJECT --plan` reports `kit` and `required`. A console Kit can plan a service. Preparing it requires a server Kit and otherwise stops with X107 before installing anything. Strict advisory policy can still request Hex metadata during checking. Only explicit console adapter imports need extra [build tools](external.md#prepare-a-project) for a cold installation. Application code supplies no download URL or installer.

`just console-kit` builds `bin/console/aivk` without the server feature. `just kit` builds the service-capable `bin/aivk`. `just build` also installs `aivc`. The [Linux targets](linux.md#choose-an-image) separate these distributions. Building the compiler from source uses the workspace checkout, a shared lockfile and a Rust cache. Application developers with a matching binary and OTP need none of those inputs. The repository does not run a binary registry or an automatic installer for missing compiler profiles.

For [online approval](issuer.md), the operator separately builds `bin/operator/aiv-issuer` with `just issuer` on Unix. Neither application Kit installs this credentialed operator process. [Follower delivery](followers.md) uses the server Kit and its [embedded PostgreSQL client](../../packages/postgres/README.md).
For the [freestanding ARM64 experiment](arm64.md), the console Kit reports `N001` on a Machine declaration. `kit-for` then builds the native compiler without server dependencies and requires it to confirm a `native` plan before installation. Services with Machine declarations remain invalid. A portable program without Machine declarations selects the console Kit. Use `just native-kit` to cross-compile it with `bin/native/aivk`. Neither Kit selection nor preparation of the [inference example](../../examples/qwen/README.md) fetches a model.

## Build a browser client

The same pure program can run on OTP or become a browser client. Choose JavaScript explicitly. Preparing a client checks its manifest, imports, types and effects. Services, infrastructure plans, external adapters and grants are rejected before installation. Emission checks JavaScript integer precision when you build.

Run `just javascript-check` to [build the same pure project](../../tests/javascript-kit.sh) with two Kit selections. Without an explicit target it selects the console Kit. With `javascript` it selects the JavaScript Kit. A Kit without the emitter can plan a JavaScript client but returns X107 if asked to prepare it.

For local development run `just javascript-kit` and use `bin/javascript/aivk build PROJECT --target javascript`. The [JavaScript backend](../../backends/javascript/README.md) emits modules without a Node installation. The [client guide](../guide/pages/browser-clients.md) shows how to call them.

## Develop a component

The [root manifest](../../Cargo.toml) is a virtual workspace. Its default member is the CLI. Select a package with `cargo test --locked -p NAME`. Use `just test` for the whole workspace with a disposable PostgreSQL cluster.

| Project | Responsibility |
|---|---|
| [compiler/frontend](../../compiler/frontend/Cargo.toml) | Lower Aiv expressions with original source offsets |
| [compiler/core](../../compiler/core/Cargo.toml) | Parser, types, inference and compiler internals with [upstream attribution](../../compiler/README.md) |
| [compiler/erlang-term-format](../../compiler/erlang-term-format/Cargo.toml) | Encoder for Erlang external terms |
| [compiler/hexpm](../../compiler/hexpm/Cargo.toml) | Hex package client library, used by the core for package metadata and versions |
| [compiler/pretty-arena](../../compiler/pretty-arena/Cargo.toml) | Document layout for generated code and printed types |
| [compiler/src-span](../../compiler/src-span/Cargo.toml) | Source spans and line numbers |
| [compiler/transition](../../compiler/transition/Cargo.toml) | What `aiv.toml` and the forms in `contracts/` can hold, how the Kit reads and writes a form, the calls to outside services, the shared diagnostics, and the transition plans with their tool `aivc` |
| [backends/beam](../../backends/beam/Cargo.toml) | Erlang generation support |
| [backends/javascript](../../backends/javascript/Cargo.toml) | Optional Rust library for client module emission and prelude linking |
| [backends/native](../../backends/native/Cargo.toml) | Optional ARM64 encoder, instruction layout and static ELF writer |
| [runtime/beam](../../runtime/beam/Cargo.toml) | OTP invocation, workers and execution templates |
| [runtime/native](../../runtime/native/mem.aivl) | Freestanding runtime written in Aiv and embedded by the native Kit |
| [packages/core](../../packages/core/Cargo.toml), [collections](../../packages/collections/Cargo.toml) and [json](../../packages/json/Cargo.toml) | Built-in language modules, such as [aiv/html](../../packages/core/html.gleam), and codecs |
| [packages/adapters](../../packages/adapters/Cargo.toml) | External signatures, pins, linking and installer |
| [packages/http](../../packages/http/Cargo.toml) and [server](../../packages/server/Cargo.toml) | Optional listener, request, transaction and maintenance templates |
| [packages/outbound](../../packages/outbound/Cargo.toml) | [Restricted HTTPS client](outbound.md) template |
| [packages/postgres](../../packages/postgres/Cargo.toml) | Rust client, catalog checks, embedded OTP client and database exercises |
| [tools/cli](../../tools/cli/Cargo.toml) | Project checks, effect analysis, planning, generation, commands and integration tests |

The [build identity](../../tools/cli/build.rs) includes compiler inputs and the selected `server`, `native` and `javascript` features. The [identity tests](../../tools/cli/tests/kit_sources.rs) change server, native and JavaScript sources independently across eight feature combinations. Each change affects only Kits that enable the corresponding feature. The identity covers each file that a Kit embeds, such as the HTTPS client for outside services. Refresh scoped approvals when changing profiles.

## Check the boundary

```sh
cargo tree --locked -p aivlang --edges normal,build --no-default-features
cargo tree --locked -p aivlang --edges normal,build --no-default-features --features native
cargo tree --locked -p aivlang --edges normal,build
cargo tree --locked -p aivlang --edges normal,build --no-default-features --features javascript
just workspace-check
just console-test
just javascript-check
```

The [cross-profile check](../../tests/workspace.sh) inspects the console, server, native and JavaScript dependency graphs, moves just the executables and examples to an empty directory, compares console and worker results and tests preparation with an empty tool path. It inspects the imports of relocated service bundles and checks startup with OTP. The console test suite uses a separate Cargo target directory to avoid replacing the executable under a concurrent server test. See [measurements and limitations](evidence.md#selecting-optional-components).

`just javascript-check` [checks client selection](../../tests/javascript-kit.sh) with and without an explicit target. `just arm64-check` [selects the native Kit](../../tests/native-kit.sh), checks its notices and builds the example with an empty tool path. See [measurements and limitations](evidence.md#selecting-optional-components).

Use separate Cargo target directories for concurrent profile checks or run them in sequence: a concurrent `kit-for` build replaces `target/release/aivk` during a test run, and tests of another Kit then meet the wrong binary.

```sh
cargo test --release --locked --offline -p aivlang --no-default-features --features javascript,native --test javascript --test kit_sources --test prepare --test arm64
```

## Running tests

Use `just acceptance` or `just aiv-check` for focused work. Both overlap with `just offline`, which uses cached crates, local OTP and a loopback socket for delivery. The [offline recipe](../../tools/offline.sh) includes the [disconnected cases](../../tools/test-disconnected.sh) from the observer, audit and infrastructure suites. It leaves the PostgreSQL [HTTP listener](../../packages/postgres/src/http.rs) and tests that need a database to `just test`.

The [round](../../tools/round-check.sh) needs Bash and jq for the local web standards and model capture fixtures. It compiles the Docker cases in `dev_web`, which run with `just dev-check`. Both round and offline use [two groups](../../tools/test-groups.sh) with two Rust test threads each for independent targets. Other binaries use Cargo's ordinary scheduling. `AIV_TEST_JOBS` accepts 1 through 16. One runs the groups in sequence. Larger values give each group half the budget, rounded down. The setting also limits the worker pools for each generated corpus and each delivery scenario. `AIV_PROMISES_JOBS` further controls the promises pool. It never changes the seeds. `AIV_TOUR_JOBS` selects 1 through 16 workers for the tour, up to four by default.

The [fixture library](../../tools/cli/tests/support/Cargo.toml) is a development dependency. `just test` and `just delivery-check` give the people, access and delivery PostgreSQL fixtures a [temporary directory](../../tools/test-beam.sh) for generated code. Only identical compilation or packaging inputs in the same run of the same Kit can reuse a successful result. Every service gets its own files. Tests with a custom compiler path still use that path. Direct Cargo runs use ordinary OTP. The two shard groups run on four disposable Docker primaries after the workspace finishes. Set `AIV_TEST_JOBS=1` for two primaries at a time.

Both the local round and the required GitHub job run `sh tools/round-browser.sh` with Chromium and loopback sockets. It checks the names of the passing regressions for caching, contrast, overflow, reflow, focus, form replies, local forms and the total of a comparison. The PostgreSQL fixture sends a stale form and checks the positions of its refusal and subsequent confirmation. The delivery tests limit each OTP process to two schedulers, so they cover fewer scheduling interleavings than a run with more schedulers.

`just test-measurements` collects protocol and view token counts and timings separately. The spelling comparison in `visibility_tokens` records a design decision. It makes no claim about accepted syntax.

## Checks that fetch files

`just offline`, `just acceptance` and `just docs-check` fetch nothing. These checks and tools can.

| Command | Files | From | When |
| --- | --- | --- | --- |
| `just arm64-strings`, in its [fold check](../../bench/arm64/unicode/fold/check.sh) | `CaseFolding.txt` of Unicode 16 and 17 | `www.unicode.org` | Only with `AIV_FETCH=1` |
| [`just qwen-nfc-check`](../../bench/qwen/nfc/check.sh) | `UnicodeData.txt`, `DerivedNormalizationProps.txt` and `NormalizationTest.txt` of Unicode 17, `NormalizationTest.txt` of Unicode 9 | `www.unicode.org` | Only with `AIV_FETCH=1` |
| [`just qwen-check`](../../examples/qwen/fetch.sh) | `LICENSE`, `tokenizer.json` and `model.safetensors`, about 1 GB | `huggingface.co` | Only with `AIV_FETCH=1` |
| [`just qwen-parity`](../../bench/qwen/parity/check.sh) | The same, `config.json`, `tokenizer_config.json` and the crates of its own workspace | `huggingface.co`, `crates.io` | Only with `AIV_FETCH=1` |
| [`just beam-libs`](../../packages/adapters/install.sh), also from `just external-check` | `decimal-3.2.1.tar` and `gleam_stdlib-0.65.0.tar` | `repo.hex.pm` | Every run |
| `just external-check` | The release records of both packages | `hex.pm` | Every run |
| [`tools/web-standards/check.sh`](../../tools/web-standards/check.sh), run by a maintainer | Two specifications and three browser support files | `html.spec.whatwg.org`, `www.w3.org`, `raw.githubusercontent.com` | Every run |
| [`packaging/linux/build.sh`](../../packaging/linux/Dockerfile) | Base images, Debian packages, crates and Gleam 1.19.2 | Docker Hub, `snapshot.debian.org`, `crates.io`, `github.com` | What the build cache lacks |

The Unicode, Qwen, Hex and Gleam files must match a pinned SHA-256 before use. With `AIV_OFFLINE=1`, the fold check reports that it was skipped if a file is missing, and the Qwen checks stop.

Docker fetches a missing image for the PostgreSQL recipes, `bench/arm64/check.sh`, `bench/qwen/check.sh` and `bench/qwen/numeric.sh`. The other ARM64 checks use `--pull=never`. Cargo fetches a missing crate in every recipe without `--offline`.
