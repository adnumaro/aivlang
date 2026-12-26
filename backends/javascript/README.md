# Aiv JavaScript backend

`aiv-javascript` emits one checked module at a time. The only direct dependencies are [aiv-core](../../compiler/core/Cargo.toml) and Camino. The library takes a typed module and its original source. It returns JavaScript text or the byte offset of an integer that would lose precision. It reads no project files and runs no subprocesses.

The [Kit](../../tools/cli/src/javascript.rs) checks the client manifest, types, imports and effects before emission. It reports unsafe integers as J002 and replaces a managed `build/js` directory only after all modules succeed. Service code, grants, infrastructure plans and external adapters are rejected. Keep the whole client safe to distribute, including private helpers.

The [emitter](src/lib.rs) uses the Gleam-derived generator. It links static imports of the root prelude at the depth of each module. Write `PRELUDE` to `aiv-runtime.mjs` (the `RUNTIME` constant) and include `LICENCE` with the generated modules. If a module keeps a value, also write `VALUES` to `aiv-value.mjs` (the `VALUE` constant). If a module imports `aiv-number.mjs` (the `NUMBER` constant), write `NUMBERS` to it. It makes numbers and equality behave as on the Erlang virtual machine. The prelude and [upstream license](../../compiler/LICENCE) retain their original bytes. See the [origin and modifications](../../compiler/README.md#origin-and-modifications).

## Build and check

Run these commands from the workspace root with stable Rust. They require neither Node nor a UI package.

```sh
cargo build --locked -p aivlang --no-default-features --features javascript --bin aivk
cargo test --locked -p aiv-javascript
cargo test --locked -p aivlang --no-default-features --features javascript --test javascript --test kit_sources
cargo test --locked -p aivlang --test javascript --test kit_sources
```

To [prepare a client Kit](../../docs/research/workspace.md#build-a-browser-client) in a fresh directory, use `just kit-for PROJECT DESTINATION javascript`. The console Kit can check the plan with `prepare PROJECT --target javascript --plan`. Only a Kit built with the emitter can prepare or build for that target.

The last command checks a default Kit. It omits the optional dependency, rejects the JavaScript target before producing output and has a distinct compiler fingerprint. The shared core still contains the upstream generator.

`just javascript-kit` installs `bin/javascript/aivk` separately from the server Kit at `bin/aivk` and the console Kit at `bin/console/aivk`. Check the active targets with `bin/javascript/aivk build --help`. The [Savia example](../../docs/research/savia.md#build-boundary) packages generated modules for a browser in a separate step.
