<!--
  SPDX-License-Identifier: Apache-2.0
  SPDX-FileCopyrightText: 2026 Aiv contributors
-->

# Gleam compiler sources used by Aiv

Aiv builds these six editable crates from the local tree. Their starting point is
[Gleam 1.19.2, commit ed41eace2dd89054eb2d744c33925261d1eff32e](https://github.com/gleam-lang/gleam/tree/ed41eace2dd89054eb2d744c33925261d1eff32e).
The original [Apache 2.0 licence](LICENCE) and copyright notices are retained.
The upstream root has no separate NOTICE file.

| Directory | Role |
| --- | --- |
| `compiler-core` | `gleam-core` parser, AST, inference, diagnostics and code generation |
| `erlang-generation` | Erlang source generation |
| `erlang-term-format` | Erlang term encoding |
| `src-span` | Source positions and spans |
| `pretty-arena` | Document layout and rendering |
| `hexpm` | Hex package metadata and dependency support |

## Import boundary

The import includes all six crate directories, their tests, snapshots, templates
and binary fixtures. The upstream compiler tests use `deny.toml` and `licences/`.
The separate CLI, language server, formatter, WebAssembly wrapper, benchmarks
and external test projects are outside Aiv’s dependency graph.

Aiv’s [root manifest](../../Cargo.toml) supplies shared workspace dependencies,
including the local path to `src-span`. The [root lockfile](../../Cargo.lock)
pins the remaining registry dependencies. Cargo can still need crates.io on
a fresh machine. It needs no Git checkout of Gleam.

At import, all Rust sources and fixtures match the pinned commit. Only two
upstream manifests differ. Aiv removes unused `lsp-server` and build-time
`serde_derive` from `compiler-core`, and unused `url`, `http-auth-basic` and
`prost-build` from `hexpm`. The generated protobuf sources are already present.
Restore the build dependency before using the optional regeneration instructions
in `hexpm/build.rs`. This file and `.gitignore` are local additions. The ignore
exception keeps `compiler-core/src/build/` under version control.

## Check a change

Run these commands from the Aiv repository root. The default member is Aiv.

```sh
cargo tree --locked --workspace --depth 0
cargo build --locked
cargo test --locked
cargo test --locked -p gleam-core --lib parse::
INSTA_UPDATE=no cargo test --locked --workspace --exclude aivlang
```

The last command checks the six imported crates without updating expected
snapshots. Review any changed diagnostics and their fixtures together. For an
upstream refresh, compare the six directories, `LICENCE`, `licences/` and
`deny.toml` against the pinned tree first. Preserve local changes, update the
revision here and review the lockfile diff before rerunning both suites.
