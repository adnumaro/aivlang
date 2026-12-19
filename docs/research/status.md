# What works in Aiv today

**Aiv 0.1.0 can check, compile and run programs.** All 30 local tests passed. The compiler already enforces architectural rules. Autonomous generation from natural language, independent acceptance checks and production monitoring are development goals.

## Product inventory

| Component | Status | Verified scope |
|---|---|---|
| Rust compiler | Available | Aiv Kit, project configuration in `aiv.toml` and `.aivl` sources |
| Gleam core | Available | Pinned dependency on 1.19.2 without a full fork |
| Types and expressions | Available | Static typing, inference, algebraic and opaque types, patterns and `case` within the supported subset |
| Erlang and BEAM | Available | Erlang generation and packaging as an `.escript` |
| Module architecture | Available | Allowed modules, imports, cycles, exports and explicit calls |
| Effects and capabilities | Partial | Five effects and per-module grants. First-order analysis |
| AI tooling | Partial | `context`, `inspect` and JSON diagnostics for a local project |
| Data and runtime | Partial | Console, clock and an in-memory store private to one process |
| External experiments | Pilot | [Six one-attempt submissions and observed writes](evaluation.md). [Seven policy tests](lab/test_policy.py) compare two snapshots outside the compiler |
| Autonomous development | Proposed | Interpreting intent, resolving ambiguity, generating code and repairing it |
| Observability | Proposed | Tracing a rule through execution. Compile-time diagnostics are available today |
| Concurrency and ownership | Pending | Typed actors, supervision, consumable permissions and borrowing |
| Ecosystem and performance | Pending | Native interoperability for applications, standard library, packages, editor tools and distribution |

The compiler is written in Rust. Aiv programs cannot yet call arbitrary external Rust functions. BEAM supports processes, but Aiv still lacks typed actor protocols.

## How Aiv builds a program

The manifest informs checks both before and after type analysis. Aiv can reject a forbidden import before inferring types. Detecting a write hidden behind a helper requires analyzing resolved calls.

1. [Load the project](../../src/project.rs) and check the manifest. The entry module must expose `main()`.
2. Process [Aiv syntax](../../src/syntax.rs), retaining contracts and the original source locations for diagnostics.
3. Use [Gleam core](../../src/backend.rs) to parse the underlying language, infer types and resolve symbols.
4. [Check effects and capabilities](../../src/effects.rs) against the typed syntax tree and policy, including verifiable indirect calls.
5. Depending on the command, [return the context](../../src/context.rs) or generate Erlang and [package the program](../../src/runtime.rs) for BEAM.

## Local verification

The December 19, 2026 run used `cargo test --locked --offline` with dependencies already available. All 7 unit tests, 20 [CLI tests](../../tests/cli.rs) and 3 [BEAM execution tests](../../tests/beam.rs) passed. The local binary also ran the following checks on two examples. These results apply to the tested revision.

```sh
./bin/aivk check examples/chapters --json
./bin/aivk run examples/chapters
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

The [language reference](../../README.md) explains how to reproduce these runs, use the commands and build Aiv.

## Which errors still get through?

| Attempt in the publishing example | Observed result |
|---|---|
| Import the store from the interface without authorization | Rejected · `A002` |
| Use the store to write without permission | Rejected · `E301` |
| Write indirectly from a query | Rejected · `E201` |
| Grant additional permissions by editing the local manifest | Accepted · no protected baseline |
| Save a membership using the generic `Write` grant for chapters | Accepted · no resource distinction |
| Return success from the denial branch without publishing | Accepted · no link between the response and the change |

The [initial permission tests](../status-0.1.0.md) and [lab](results.md) explain why the last three rows shape the next version. Passing all 30 tests establishes that the prototype satisfies this test suite. A program can still express an incorrect business rule.

## How much context does the agent need?

The original Spanish revision of `chapters` was measured with `o200k_base`, counting the manifest and each source file separately. We compared the full project with the file being edited plus the JSON returned by `context`.

| Input | Tokens | Reduction from full project |
|---|---:|---:|
| Entire application | 472 | — |
| Entry point and context | 218 | 53.8% |
| Domain and context | 167 | 64.6% |
| Publication and context | 388 | 17.8% |

**English rerun.** The same [measurement procedure](../status-0.1.0.md) gives **461 tokens** for the complete example. Including JSON context, the entry point uses 218 tokens, the domain 163 and publication 381. The wording of the files changed. No improvement in the implementation was inferred from the difference. The [context lab](results.md) lets you vary the scale. End-to-end cost includes interpreting the request, asking questions, testing, correcting, verifying and maintaining the application. We still need a comparison with an equivalent implementation in Gleam.
