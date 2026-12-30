<!--
  SPDX-License-Identifier: Apache-2.0
  SPDX-FileCopyrightText: 2026 Aiv contributors
-->

# Aiv core

The implementation in this directory defines Aiv. Change it in place when a language decision changes. The compiler crate and the Kit share the Aiv release version from the [workspace](../Cargo.toml). The standard Gleam CLI builds the alternative profile from unchanged `.gleam` sources. `aivk check-gleam` runs our type and effect checks over that source independently. `parse_module` preserves the original grammar and reads those sources. `parse_aiv_module` adds grouping with parentheses and reads the libraries that the Kit writes in that form. The equation front end of the Kit reads Aiv.

| Component | Responsibility |
|---|---|
| [transition](transition/Cargo.toml) | Independent scanner, typed plan, policy, BEAM lowering and checked native C++23 emitter. Its standalone CLI is `aivc` |
| [frontend](frontend/Cargo.toml) | Lower Aiv field reads, object syntax, sigils and interpolation while retaining original offsets |
| [core](core/Cargo.toml) | `aiv-core` owns parsing, the AST, type inference, diagnostics and code generation |
| [erlang-generation](../backends/beam/Cargo.toml) | Erlang source generation |
| [erlang-term-format](erlang-term-format/Cargo.toml) | Erlang external term encoding |
| [src-span](src-span/Cargo.toml) | Source locations |
| [pretty-arena](pretty-arena/Cargo.toml) | Document layout and rendering |
| [hexpm](hexpm/Cargo.toml) | Package metadata and dependency support |

The [Kit](../tools/cli/src/main.rs) reads the project and its policies. Its [syntax layer](../tools/cli/src/syntax.rs) handles Aiv declarations before [calling the core](../tools/cli/src/backend.rs). [Effect analysis](../tools/cli/src/effects.rs) checks the typed tree before emission. The [runtime](../tools/cli/src/runtime.rs) compiles and packages the result. Optional Kit builds add the [JavaScript backend](../backends/javascript/README.md) and the [native ARM64 backend](../docs/research/arm64.md). A language change may involve more than one of these stages.

## Working on the compiler

Run these commands from the repository root.

```sh
cargo tree --locked --workspace --depth 0
INSTA_UPDATE=no cargo test --locked -p aiv-core --lib parse::
just core-test
just test
```

`just core-test` runs workspace tests outside the CLI, including official packages. Use `cargo test --locked -p aiv-frontend` to isolate the equation frontend. `just test` runs the whole workspace, including the compiler fixtures. For changed behavior, add a focused regression and a corresponding Aiv program when it affects the public interface. Review changes in expected diagnostics and generated output. Keep the [language reference](../docs/research/reference.md) and [interactive guide](../docs/research/README.md) current.

## Origin and modifications

The original six crates started from [Gleam 1.19.2 at ed41eace2dd89054eb2d744c33925261d1eff32e](https://github.com/gleam-lang/gleam/tree/ed41eace2dd89054eb2d744c33925261d1eff32e). We retain the [Apache 2.0 licence](LICENCE), copyright notices, dependency licences, tests and fixtures. That revision had no separate NOTICE file. The original CLI, language server, formatter and WebAssembly wrapper are outside this workspace.

Aiv changed the crate layout, package identity, workspace dependency declarations, documentation example, template check, build fingerprint, formatting and snapshot paths. Aiv consolidated repeated test inputs and corrected the cases for negative zero, panic expressions, constant imports and version ranges. The corresponding snapshots record the corrected fixtures. Aiv removed the unused HTML documentation generator, its site assets, its 60 tests and the pulldown-cmark dependency. The product guide has its own source under docs/research. The JavaScript target in the general compiler remains covered by inherited tests. A BEAM application ships only the selected modules. [Gleam compatibility](core/src/version.rs) is independent of the Aiv release number. The shared [lockfile](../Cargo.lock) pins registry dependencies. No Git checkout of Gleam is required.

Aiv removed unused `lsp-server` and build-time `serde_derive` from the compiler manifest and unused `url`, `http-auth-basic` and `prost-build` from `hexpm`. Generated protobuf sources are present. Restore the build dependency before using the optional regeneration instructions in `hexpm/build.rs`. The local ignore rule includes `core/src/build/` in version control.

The [transition compiler](transition/src/lib.rs) shares the release version, manifest and transition grammar with Kit. It has no dependency on the Gleam-derived crates. Run `cargo tree -p aiv-transition --locked` to see the complete build graph. `cargo build -p aiv-transition --locked --release` builds the standalone compiler without the Kit or Erlang. Clang is needed to compile its generated C++23.

## The equation parser

[The token entry point](core/src/parse.rs) accepts spanned tokens from the [equation parser](../tools/cli/src/equations.rs). It preserves source byte coordinates when the Kit supplies visibility, imports and punctuation. [The manifest](transition/src/manifest.rs) carries optional intent. The Kit checks its parameter and call references after inference. See the [language reference](../docs/research/reference.md).
