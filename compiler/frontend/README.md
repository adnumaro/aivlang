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

The caller selects the edition, tokenizes the original source with
`make_equation_tokenizer`, checks the surface grammar and lowers case layout
and any edition 4 chains. Give [lower_expressions](src/lib.rs) the logical
module name, the same source, those tokens and the approved imports for
that module. Token spans must refer to UTF-8 byte boundaries in that source.

The order of the passes matters.

1. [Sigils](src/sigils.rs) expand first. A print can introduce interpolation.
   A trace site uses the enclosing equation and the original byte offset.
2. [Interpolation](src/string_syntax.rs) preserves the spans of variable names.
3. [Field reads](src/field_syntax.rs) expand before [object literals](src/object_syntax.rs)
   so that nested values reach the core expression parser in ordinary syntax.
4. The first compact JSON use needs an approved `aiv/json` import.
   Malformed fields and objects retain their original syntax diagnostics.

The result carries the expanded tokens and an `error_sigil` flag. The
caller uses that flag to reject a local `Error` constructor that would
capture `~e`. It also resolves imports, checks effects, validates types
and enforces the project policy. Passing the import check alone cannot
authorize an effect.

The Kit shares `declarations` with the trace pass and `boolean` with field
fallbacks. A lowercase Boolean spelling can still be a bound identifier
where the project's edition permits one.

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
