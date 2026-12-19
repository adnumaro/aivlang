# What works in Aiv today

**Aiv 0.2.0-dev.1 checks which store an operation may use.** A write to a named store returns a receipt that belongs to that store. This development preview covers one part of 0.2. Autonomous generation from natural language, independent acceptance checks and production monitoring are development goals.

## Product inventory

| Component | Status | Verified scope |
|---|---|---|
| Rust compiler | Available | Aiv Kit, project configuration in `aiv.toml` and `.aivl` sources |
| Gleam core | Available | Pinned dependency on 1.19.2 without a full fork |
| Types and expressions | Available | Static typing, inference, algebraic and opaque types, patterns and `case` within the supported subset |
| Erlang and BEAM | Available | Erlang generation and packaging as an `.escript` |
| Module architecture | Available | Allowed modules, imports, cycles, exports and explicit calls |
| Effects and capabilities | Partial | First-order analysis, direct grants, named read and write effects and transitive contracts |
| AI tooling | Partial | `context`, `inspect` and JSON diagnostics for a local project |
| Data and runtime | Partial | Console, clock, separate in-memory stores and opaque keys and receipts per named store |
| External experiments | Pilot | [Six one-attempt submissions and observed writes](evaluation.md). [Eight policy tests](lab/test_policy.py) compare two snapshots outside the compiler |
| Autonomous development | Proposed | Interpreting intent, resolving ambiguity, generating code and repairing it |
| Observability | Proposed | Tracing a rule through execution. Compile-time diagnostics are available today |
| Concurrency and ownership | Pending | Typed actors, supervision, consumable permissions and borrowing |
| Ecosystem and performance | Pending | Native interoperability for applications, standard library, packages, editor tools and distribution |

The compiler is written in Rust. Aiv programs cannot yet call arbitrary external Rust functions. BEAM supports processes, but Aiv still lacks typed actor protocols.

## How Aiv builds a program

The manifest informs checks both before and after type analysis. Aiv can reject a forbidden import before inferring types. Detecting a write hidden behind a helper requires analyzing resolved calls.

1. [Load the project](../../src/project.rs) and check the manifest. [Generate one module per named store](../../src/resources.rs). The entry module must expose `main()`.
2. Process [Aiv syntax](../../src/syntax.rs), retaining contracts and the original source locations for diagnostics.
3. Use [Gleam core](../../src/backend.rs) to parse the underlying language, infer types and resolve symbols.
4. [Check effects and capabilities](../../src/effects.rs) against the typed syntax tree and policy, including verifiable indirect calls.
5. Depending on the command, [return the context](../../src/context.rs) or generate Erlang and [package the program](../../src/runtime.rs) for BEAM.

## Local verification

On December 19, 2026, `cargo test --locked` passed 42 tests. They cover 10 unit cases, 20 [CLI cases](../../tests/cli.rs), 3 [BEAM cases](../../tests/beam.rs) and 9 [resource cases](../../tests/resources.rs). The [change log](changelog.md) identifies the exact revision and test names. Reproduce the example with the current binary.

```sh
./bin/aivk check examples/publishing --json
./bin/aivk run examples/publishing
./bin/aivk check examples/rejected --json
```

The first command reports three modules. The second publishes “The Threshold” and rejects the second attempt in the same process. The third command must fail. In [the rejected program](../../examples/rejected/src/main.aivl), a query calls a private function that writes to the store.

```gleam
import aiv/store

// The module can write, but this query must not.
pub query main() -> Nil {
  remember()
}

fn remember() -> Nil {
  store.put("last_chapter", "42")
}
```

```text
E201 · Write exceeds the contract of main.main
main.main → main.remember → aiv/store.put
```

The [getting started guide](../../README.md) explains how to reproduce these runs, use the commands and build Aiv.

## Which errors still get through?

| Attempt in the publishing example | Observed result |
|---|---|
| Import an unlisted module from the interface | Rejected · `A002` |
| Call `chapters.put` from the entry point even though it may call `publish.run` | Rejected · `E301` |
| Write indirectly from a query | Rejected · `E201` |
| Grant additional permissions by editing the local manifest | Accepted · no protected baseline |
| Write to memberships with only chapter authority, even through an alias | Rejected · `E301` when the module is imported |
| Pass a membership key, a plain string or an invented receipt | Rejected · `T001` |
| Return `Ok("published")` from the service | Rejected · the signature requires a `chapters.Receipt` |
| Read one chapter and write another or reuse a receipt for an earlier write | Accepted · no link to this request |
| Print a false message from the entry point | Accepted · printing is authorized |

**Reproduce the boundary in a disposable copy.** In the [publication service](../../examples/publishing/src/narrative/publish.aivl), keep `chapters.get(key)` and change only the first argument of `chapters.put`. Replacing it with `"membership:42"` fails type checking. Replacing it with `chapters.key("43:7")` compiles. The sample reads `42:7` twice, writes `43:7` twice and prints “Chapter published” twice. This is the next failure to address.

In [the older project](../../examples/chapters/src/narrative/publish.aivl), `store.put("membership:42", ...)` still compiles because the original store accepts any string key. The [runtime](../../runtime/aiv_rt.erl) keeps that store separate from all named stores. None of these examples enforce persistent commits or current user authorization.

## How much context does the agent need?

**Historical figures for 0.1.0 only.** We have not measured the new example, its context cost or its effect on repairs. The original Spanish revision of `chapters` was measured with `o200k_base`, counting the manifest and each source file separately. We compared the full project with the file being edited plus the JSON returned by `context`.

| Input | Tokens | Reduction from full project |
|---|---:|---:|
| Entire application | 472 | — |
| Entry point and context | 218 | 53.8% |
| Domain and context | 167 | 64.6% |
| Publication and context | 388 | 17.8% |

**English rerun.** The same [measurement procedure](../status-0.1.0.md) gives **461 tokens** for the complete example. Including JSON context, the entry point uses 218 tokens, the domain 163 and publication 381. The wording of the files changed. No improvement in the implementation was inferred from the difference. The [context lab](results.md) lets you vary the scale. End-to-end cost includes interpreting the request, asking questions, testing, correcting, verifying and maintaining the application. We still need a comparison with an equivalent implementation in Gleam.
