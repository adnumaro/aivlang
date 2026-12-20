# Aiv JavaScript backend

`aiv-javascript` emits one checked module at a time. The only direct dependencies are [aiv-core](../../core/compiler/Cargo.toml) and Camino. The library takes a typed module and its original source. It returns JavaScript text or the byte offset of an integer that would lose precision. It reads no project files and runs no subprocesses.

The [Kit](../../src/javascript.rs) checks the Edition 4 client manifest, types, imports and effects before emission. It reports unsafe integers as J002 and replaces a managed `build/js` directory only after all modules succeed. Service code, grants, infrastructure plans and external adapters are rejected. Keep the whole client safe to distribute, including private helpers.

The [emitter](src/lib.rs) uses the Gleam-derived generator. It links static imports of the root prelude at the depth of each module. Write `PRELUDE` to `aiv-runtime.mjs` (the `RUNTIME` constant) and include `LICENCE` with the generated modules. The prelude and [upstream license](../../core/LICENCE) retain their original bytes. See the [origin and modifications](../../core/README.md#origin-and-modifications).

## Build and check

Run these commands from the workspace root with stable Rust. They require neither Node nor a UI package.

```sh
cargo build --locked -p aivlang --features javascript --bin aivk
cargo test --locked -p aiv-javascript
cargo test --locked -p aivlang --features javascript --test javascript --test kit_sources
cargo test --locked -p aivlang --test javascript --test kit_sources
```

The last command checks a default Kit. It omits the optional dependency, rejects the JavaScript target before producing output and has a distinct compiler fingerprint. The shared core still contains the upstream generator.

`just build` installs the development Kit with JavaScript enabled. `just kit` installs the default Kit. Both write `bin/aivk`. Check the active targets with `bin/aivk build --help`. The [Savia example](../../docs/research/savia.md#build-boundary) packages generated modules for a browser in a separate step.
