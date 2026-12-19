# What works in Aiv today

**Aiv 0.2.0-dev.2 binds a write to a request in the new publishing example.** The compiler limits the service to one operation. At execution time a library checks the requested revision, returns the original receipt on retry and verifies which request it belongs to. This preview covers one BEAM process.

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
| Data and runtime | Partial | Console, clock, raw and conditional stores, opaque requests and receipts, process-local history |
| External experiments | Pilot | [Six one-attempt submissions and observed writes](evaluation.md). [Nine policy tests](lab/test_policy.py) compare two snapshots outside the compiler |
| Autonomous development | Proposed | Interpreting intent, resolving ambiguity, generating code and repairing it |
| Observability | Partial | [Test-only write traces](../../tests/intent.rs) are available. Connecting product rules to production events is future work |
| Concurrency and ownership | Pending | Typed actors, supervision, consumable permissions and borrowing |
| Ecosystem and performance | Pending | Native interoperability for applications, standard library, packages, editor tools and distribution |

The compiler is written in Rust. Aiv programs cannot yet call arbitrary external Rust functions. BEAM supports processes, but Aiv still lacks typed actor protocols.

## How Aiv builds a program

The manifest informs checks both before and after type analysis. Aiv can reject a forbidden import before inferring types. Detecting a write hidden behind a helper requires analyzing resolved calls.

1. [Load the project](../../src/project.rs) and check the manifest. Generate [raw stores](../../src/resources.rs) or [conditional libraries](../../src/once.rs) from approved imports. The entry module must expose `main()`.
2. Process [Aiv syntax](../../src/syntax.rs), retaining contracts and the original source locations for diagnostics.
3. Use [Gleam core](../../src/backend.rs) to parse the underlying language, infer types and resolve symbols.
4. [Check effects and capabilities](../../src/effects.rs) against the typed syntax tree and policy, including verifiable indirect calls.
5. Depending on the command, [return the context](../../src/context.rs) or generate Erlang and [package the program](../../src/runtime.rs) for BEAM.

## Local verification

The [test record](changelog.md) for December 19, 2026 lists 47 passing tests. They include 10 unit cases, 20 [CLI cases](../../tests/cli.rs), 3 [BEAM cases](../../tests/beam.rs), 13 [resource cases](../../tests/resources.rs) and 1 [write observer](../../tests/intent.rs). Reproduce the example from the repository root.

```sh
just demo
./bin/aivk check examples/intent --json
./bin/aivk context narrative/publish examples/intent --json
./bin/aivk check examples/rejected --json
```

The demo publishes “The Threshold” once and verifies the retry. The compiler reports three modules including the generated library. The service has no direct grants. Its context lists only `aiv/once/chapters.commit`. The last command must fail. In [the rejected program](../../examples/rejected/src/main.aivl), a query calls a private function that writes to the store.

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

The [entry point](../../examples/intent/src/main.aivl) supplies the draft and creates the request. The [service](../../examples/intent/src/narrative/publish.aivl) can commit that request. The [manifest](../../examples/intent/aiv.toml) gives it no other source of requests. The [library](../../runtime/once.gleam) accepts a single request instead of a second key or a replacement value.

| Attempt | Enforced outcome |
|---|---|
| Inside the service, replace `chapters.commit(request)` with `chapters.commit(chapters.request("43", 7, "other"))` | Compiler rejects the call to `request` with `A010`, including through an alias |
| Construct a request or receipt by hand, swap resources or return a string for success | Compiler rejects the value with `T001` |
| Enable raw storage or raw grants for the same resource | Compiler rejects the manifest with `A008` |
| Commit an outdated revision with a new request ID | Runtime returns `Stale` without writing |
| Retry a successful ID with the original key and revision | Original receipt, even after a later edit. No new write |
| Change the key or revision of a successful ID | Runtime returns `Conflict` without writing |
| Publish the current revision again with a fresh ID | Runtime returns `Duplicate` without writing |
| Confirm a different request's receipt | Runtime returns `Mismatch` |
| Omit the call, issue the wrong request in trusted code, skip confirmation or print a misleading message | Still possible. Verify against the original requirement outside the patch |

**Observed writes.** The [observer](../../tests/intent.rs) loads the packaged BEAM code and traces `erlang:put/2` independently of the response. Across six staging attempts, twelve service calls and seven confirmations, two new drafts and two publications caused exactly four dictionary updates. The other 21 operations produced none. The test compares complete states after each write. This is an automated regression check with public inputs.

**What changed.** In [the previous sample](../../examples/publishing/src/narrative/publish.aivl), keeping the read of `42:7` and changing the write key to `chapters.key("43:7")` still compiles and produces two success messages. The optional library removes that second choice from the service. Raw stores retain their original semantics. Request IDs are reserved on success only. History grows until process exit. Authorization, notifications, concurrent publication and restart recovery remain open.

## How much context does the agent need?

**Current preview.** The [source and context measurement](evaluation.md) compares both examples with the same compiler. The service plus one context query falls from 372 to 154 tokens. The entry point query grows from 198 to 218. These counts exclude agent decisions, repairs and implementation of the shared library.

**Historical figures for 0.1.0 only.** The original Spanish revision of `chapters` was measured with `o200k_base`, counting the manifest and each source file separately. We compared the full project with the file being edited plus the JSON returned by `context`.

| Input | Tokens | Reduction from full project |
|---|---:|---:|
| Entire application | 472 | — |
| Entry point and context | 218 | 53.8% |
| Domain and context | 167 | 64.6% |
| Publication and context | 388 | 17.8% |

**English rerun.** The same [measurement procedure](../status-0.1.0.md) gives **461 tokens** for the complete example. Including JSON context, the entry point uses 218 tokens, the domain 163 and publication 381. The wording of the files changed. No improvement in the implementation was inferred from the difference. The [context lab](results.md) lets you vary the scale. End-to-end cost includes interpreting the request, asking questions, testing, correcting, verifying and maintaining the application. We still need a comparison with an equivalent implementation in Gleam.
