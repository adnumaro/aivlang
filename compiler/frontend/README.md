<!--
  SPDX-License-Identifier: Apache-2.0
  SPDX-FileCopyrightText: 2026 Aiv contributors
-->

# Aiv equation frontend

`aiv-frontend` expands sigils, interpolated strings, field reads and JSON
objects in Aiv equations. It operates in memory on `aiv-core` tokens. It
uses the shared identifier rules and diagnostic type from `aiv-transition`.
There is no dependency on the Kit or the application runtime.

## Calling the frontend

The caller tokenizes the original source, checks the surface grammar and
lowers layout, names, types and chains. Give [lower_expressions](src/lib.rs)
the logical module name, the same source, those tokens and the approved
imports for that module. Token spans must refer to UTF-8 byte boundaries in
that source.

The order of the passes matters.

1. [Interpolation](src/string_syntax.rs) preserves the spans of variable names.
2. [Field reads](src/field_syntax.rs) expand before [object literals](src/object_syntax.rs)
   so that nested values reach the core expression parser in ordinary syntax.
3. The first compact JSON use needs an approved `aiv/json` import.
   Malformed fields and objects retain their original syntax diagnostics.

The result is the list of expanded tokens. The caller resolves imports, checks
effects, validates types and enforces the project policy. Passing the import
check alone cannot authorize an effect.

The Kit shares `declarations` with its other passes.

## Verify

Run the [frontend tests](tests/lowering.rs) from the workspace with cached
Rust dependencies. They require no OTP, network, database or credentials.

```sh
cargo test --locked --offline -p aiv-frontend
```

For integration checks with local OTP, exercise the public Aiv programs
through the Kit.

```sh
cargo test --locked --offline -p aivlang --test sigils --test string_syntax --test field_syntax --test object_syntax --test boolean_literals --test equation_edits
```
