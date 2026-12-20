# Run Aiv on Linux

The local image includes native `aivk` and `aivc` executables, Erlang/OTP 29, Clang 19 and the compiled Postgrex driver. Build it from a clean checkout with a local Docker Engine, Buildx and a POSIX shell. The first build downloads dependencies. The host needs neither Rust nor Mix.

The [experimental ARM64 target](arm64.md) uses a separate `just native-kit` build. The `kit`, `kit-files`, `server` and full `aiv` images omit the ARM64 emitter, the native backend and its runtime. Cargo reads the backend manifest during workspace resolution. The optional inference program, its tokenizer and its weights stay outside the image build context.

## Choose an image

Use a named Docker target to limit the installation. BuildKit skips the unrelated stages. These are local builds from the workspace. The standard image below still includes the full toolchain.

```sh
docker buildx build --load --target kit -f packaging/linux/Dockerfile -t aiv:kit .
docker run --rm -i --network none aiv:kit single < examples/equations/src/main.aivl
docker buildx build --load --target server -f packaging/linux/Dockerfile -t aiv:server .
```

The `kit` target carries OTP and the console build of `aivk`. It can [plan](workspace.md) a service and rejects service preparation with X107. The `server` target includes the server build of `aivk` and the locked BEAM driver for serving or bundling a PostgreSQL application. Both exclude the external adapters, Clang toolchain and separate `aivc` executable. Their non-root users cannot install new components into the image. Choose a suitable image when building it. The server stage prepares and bundles a fresh service without network access. To deploy only the resulting application, use the [bundle procedure](bundle.md).

### Export the Kit without the image

On a compatible Linux host with OTP installed, only the executable and its notices need to move between machines. Use a fresh output directory and keep the exported files together. For example, on an ARM64 builder run the following command.

```sh
docker buildx build --platform linux/arm64 --target kit-files \
  --output type=local,dest=target/kit-linux-arm64 -f packaging/linux/Dockerfile .
```

The export contains `bin/aivk` and `notices/`. It carries no application, driver, adapter, OTP runtime or Rust toolchain. Put it in an operator-controlled location on a matching host with compatible system libraries. Use this exported executable for console programs and workers. For a service choose the server Kit before you [prepare the project](external.md#prepare-a-project). Keep build tools and package downloads on the build host when shipping a server bundle.

## Install and run

The image includes [two pinned adapters](external.md) and curl for the HTTPS advisory check. Run `docker run --rm "$image" run /opt/aiv/examples/external` after setting `image` below. The packaged example uses strict policy and requires access to Hex. The build also runs a temporary copy offline with advisory lookup explicitly skipped.

Run the build script from the repository root on the target architecture. These commands work on Linux ARM64 and on an Apple Silicon Mac with a Linux ARM64 Docker engine.

```sh
packaging/linux/build.sh arm64
image=aiv:0.2.0-dev.34-linux-arm64
docker run --rm --network none "$image" --version
docker run --rm -i --network none "$image" single < examples/equations/src/main.aivl
```

The last command prints `Hello, Aiv!`. The entry point is `aivk`. To compile and run the [native transition](../../examples/transfer/src/inventory.aivl), use a shell in the same image.

```sh
docker run --rm --network none --entrypoint sh "$image" -ec '
  aivc build inventory.step /opt/aiv/examples/transfer -o inventory
  echo "10 0 0 9 2 1 4 9" | ./inventory
'
```

Expect `6 4 0 10 9 0`. The console project uses edition 4. The transfer project retains its own manifest edition. Each container runs as UID and GID 10001 in a writable `/work`. Copy bundled projects there before running commands that write a project build directory. Mount only the intended project when working with local files.

## Check a real service

The integration script requires OpenSSL on the host. It uses sockets and a real PostgreSQL 19 container. It is separate from the offline checks.

```sh
packaging/linux/service-smoke.sh "$image"
```

The script creates an isolated database and separate logins. It runs the [web starter](starter.md), [bundles the result](bundle.md) and starts the executable with `ERL_LIBS` removed. The two containers share only loopback networking. No host port is published. The script generates disposable credentials, supplies them through standard input or inside the containers, and stores the identity file and the database on temporary memory filesystems. It removes both containers on exit.

Two authenticated PUT requests must return the same version 1 receipt. The script checks the active grants, audits the encrypted history with `--deep` and counts one ledger row through SQL. This checks local startup and a retry. The PostgreSQL adapter requires loopback and the exercise provides no public endpoint or persistent deployment.

### Independent documents on Linux ARM64

The dev.27 integration check packaged [independent documents](documents.md) on an ARM64 Mac using `bin/aivk bundle examples/documents --out service`. The 1,910,669-byte archive passed `--check` and ran under an unprivileged user in `erlang:29-slim` on Linux ARM64. The Kit provisioned a separate disposable PostgreSQL 19 database and activated the project directory before the Linux process started. The application used the driver in the archive and shared the database's loopback interface.

The client created metadata and one flow, repeated the same write, listed the flow and read its empty presence roster. Each call returned 200. A separate ledger count found three frames for metadata, the catalog and the document. An earlier client attempt stopped before sending a request because the minimal image lacked the CA bundle expected by OTP's HTTP client. The repeat supplied a read-only system CA bundle. This checks portability of the generated application. The compiler image matrix has its own verification below.

## Verify amd64

On an x86-64 Linux host, build and run both checks with one command.

```sh
packaging/linux/build.sh amd64 --service
```

This loads `aiv:0.2.0-dev.34-linux-amd64` into the local engine. The [manual workflow](../../.github/workflows/linux.yml) runs the same checks on a native runner for each architecture. It has read access to repository contents and publishes nothing.

The [dev.25 native run](https://github.com/adnumaro/aivlang/actions/runs/50613030628) passed on both AMD64 and ARM64. Each runner built its own image, checked offline package decisions, ran the inventory transition and confirmed a single revision after two HTTP writes against PostgreSQL 19. The run used commit `2d24eab`. Later documentation and measurement records do not change the image inputs.

On Apple Silicon, amd64 emulation failed in OTP's `prim_tty` before Hex compiled. A separate driver-only experiment with `+JMsingle true` built Hex and started Postgrex 0.23.1 on x86-64 OTP 29. That flag enables writable executable JIT mappings and is absent from the distributed image. Use the native runner for x86-64.

## Build inputs

The adapter stage reads the [pinned installer](../../packages/adapters/install.sh), borrows the driver toolchain's Elixir compiler and verifies the architecture-specific Gleam 1.19.2 download. The final image contains five adapter modules and their notices. The [smoke test](../../packaging/linux/build.sh) rejects a runtime with Mix, Cargo, Gleam CLI or Elixir CLI present. It also checks all three external policies with networking disabled. Online advisory checks use curl and system certificate authorities.

`packaging/linux/Dockerfile` pins multi-architecture image digests and signed Debian snapshots. Cargo builds both release executables with the workspace lockfile and two jobs. The adjacent `Dockerfile.dockerignore` allows the sources used by [the Kit fingerprint](../../tools/cli/build.rs), notices and selected example files. It excludes Git metadata, host binaries, environment files, project build output and the top-level test and benchmark directories.

The Elixir stage builds Hex 2.8.0 from a checksum-pinned archive because the prebuilt archive failed to load on OTP 29. Mix checks the driver lockfile, then compiles dependencies without network access. The final image sets `ERL_LIBS=/usr/local/bin/aiv-libs` for the Elixir, Logger and driver bytecode. The compiler checks run without networking and verify the image architecture, ELF headers, versions, driver startup and both example results. The pins make the inputs repeatable. Image digests can still vary with build metadata.
