# What works in Aiv today

**Aiv 0.2.0-dev.11 ships [edition 3 equations](equations.md) and [selectable lessons](topics.md).** New projects select edition 3. Existing manifests without an edition still select 1. The [Luna study](luna.md) tests delivery and subsequent change. The [infrastructure chapter](infra.md) covers typed service generation. The [backend trial](service.md) covers recovery and the [native compiler](native.md) targets pure integer transfers.

The [approval example](../../examples/approval/src/main.aivl) obtains its ordered nominal inputs from a trusted manifest and infers the final result. Query only its type with `aivk describe main.allowed examples/approval --signature`. [Twelve new Luna edits](topics.md) test contract inference and indented cases without lessons. All six traversals passed. Three of six nominal edits attempted to use an absent function. [Sigils](equations.md) distinguish printing, returning a recoverable error and observing a result. A [reading trial](topics.md) covers edits with no lesson. Compiler changes followed that trial, so its replay is a regression test.

## Product inventory

| Component | Status | Verified scope |
|---|---|---|
| Rust compiler | Available | Aiv Kit, project configuration in `aiv.toml` and `.aivl` sources |
| Aiv core | Available | [Seven core crates](../../core/README.md) including `aiv-core` for parsing, inference and code generation. Six originate in Gleam 1.19.2. The transition crate has its own parser and typed representation |
| Types and expressions | Available | Static typing, inference, algebraic and opaque types, patterns and `case` within the supported subset |
| Erlang and BEAM | Available | Erlang generation and packaging as an `.escript` |
| Module architecture | Available | Allowed modules, imports, cycles, exports and explicit calls |
| Effects and capabilities | Partial | First-order analysis, direct grants, named read and write effects and transitive contracts |
| Native transfers | Experimental | [aivc](../../core/transition/src/main.rs) targets one closed transition with checked arithmetic. The Kit can build the same source into a BEAM app |
| Edition 3 | Preview | Equations, optional nominal input contracts, indented cases, leading bindings, Boolean decision rows, private variants, lowercase Booleans, print/error/trace sigils, checked JSON objects and fields, string interpolation, explicit effects and inferred signatures |
| AI tooling | Partial | `single`, `describe`, `teach`, `ticket`, `compose`, `focus`, `fill`, `context --types`, `inspect`, `suggest` and JSON diagnostics for a valid local project |
| Ordinary Gleam | Available for a subset | `check-gleam` validates unchanged source with explicit policy. The stock Gleam compiler still builds it |
| Sequential workflow | Available | `aiv/flow` shares versioning, replay and ordered delivery in memory. Four named, pure callback positions |
| Contract generation | Experimental | Six optional declarations under `infra/`. Build a bounded public read service with `aivk serve`. Custom adapters retain responsibility for authorization and external effects |
| Persistent storage | Opt-in local adapter | [WAL receipts with request binding, revision checks and replay](service.md). Earlier [SQLite host and separate oracle](delivery.md) with local crash and concurrency tests |
| Data and runtime | Partial | Console, clock, raw and conditional stores, typed dictionaries, opaque requests and receipts, shared conditional history in one VM |
| External experiments | Measured | [Six languages and three workloads](benchmarks.md). [Six one-attempt submissions and observed writes](evaluation.md). [Nine policy tests](lab/test_policy.py) compare two snapshots outside the compiler |
| Autonomous development | Proposed | The controller can combine proposals. Interpreting product intent and deciding when behavior is adequate remain outside Kit |
| Observability | Partial | [In-memory observer and JSON Lines](../../tests/intent.rs) for conditional operations. The service host has a separate, optional outcome observer. No independent audit log |
| Concurrency and ownership | Partial | Bounded worker pool, concurrent readers and one writer per SQLite database. The in-memory ledger still has its own owner. Typed actors, supervision and borrowing remain open |
| Ecosystem and performance | Pending | Native interoperability for applications, standard library, packages, editor tools and distribution |

The compiler is written in Rust. Aiv programs cannot yet call arbitrary external Rust functions. BEAM supports processes, but Aiv still lacks typed actor protocols.

## How Aiv builds a program

The manifest informs checks both before and after type analysis. Aiv can reject a forbidden import before inferring types. Detecting a write hidden behind a helper requires analyzing resolved calls.

1. [Load the project](../../src/project.rs) and check the manifest. Generate [raw stores](../../src/resources.rs) or [conditional libraries](../../src/once.rs) from approved imports. The entry signature selects a console, a pure JSON worker or a transaction vote.
2. Translate [equations](../../src/equations.rs) or process [ordinary Aiv syntax](../../src/syntax.rs), retaining contracts and the original source locations for diagnostics.
3. Use [Aiv core](../../core/compiler/src/parse.rs) through the [compiler integration](../../src/backend.rs) to parse the underlying language, infer types and resolve symbols.
4. [Check effects and capabilities](../../src/effects.rs) against the typed syntax tree and policy, including verifiable indirect calls.
5. Depending on the command, [return the context](../../src/context.rs) or generate Erlang and [package the program](../../src/runtime.rs) for BEAM.

## Local verification

The [test record](changelog.md) counts **277 Aiv tests** (256 Kit and runtime, 19 transition and 2 parser), plus **3,701 tests inherited from Gleam**. The standalone web documentation generator and its 60 tests were retired. [Worker tests](../../tests/worker.rs) and [package tests](../../tests/package.rs) cover the service ABI and linker. Earlier suites cover [compiler guidance](../../tests/teaching.rs), [ordinary Gleam editing](../../tests/gleam_edit.rs), [composition](../../tests/compose.rs), [Aiv transitions](../../tests/transitions.rs) and [the independent CLI](../../core/transition/tests/cli.rs). Run `just test` for the workspace and guide, `just core-test` for the seven core crates or `just bench-check` with the [comparison tools](../../bench/README.md) for executable evidence. Reproduce the example from the repository root.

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
| Remove the only reachable commit via `fill` | `C005` rejects the changed effect set. Retaining a call in an unreachable branch can pass |
| Omit the call in an unrestricted source change, issue the wrong request in trusted code, skip confirmation or print a misleading message | Still possible. Verify against the original requirement outside the patch |

**Observed writes.** The [observer](../../tests/intent.rs) loads the packaged BEAM code and traces `erlang:put/2` independently of the response. Across six staging attempts, twelve service calls and seven confirmations, two new drafts and two publications caused exactly four dictionary updates. The other 21 operations produced none. The test compares complete states after each write. This is an automated regression check with public inputs.

**What changed.** In [the previous sample](../../examples/publishing/src/narrative/publish.aivl), keeping the read of `42:7` and changing the write key to `chapters.key("43:7")` still compiles and produces two success messages. The optional library removes that second choice from the service. Raw stores retain their original semantics. Request IDs are reserved on success only. One owner retains conditional history until exit. Callers on the same node share it. Owner failure blocks operations. Authorization, notifications, distribution and restart recovery remain open.

## How much context does the agent need?

**Scoped edits.** See the [paired cost study](delivery.md) for 49 individual edits, including cases where context grows.

**Previous interface.** The [source and context measurement](evaluation.md) compares both examples with the same compiler. The service plus one context query falls from 372 to 154 tokens. The entry point query grows from 198 to 218. These counts exclude agent decisions, repairs and implementation of the shared library.

**Historical figures for 0.1.0 only.** The original Spanish revision of `chapters` was measured with `o200k_base`, counting the manifest and each source file separately. We compared the full project with the file being edited plus the JSON returned by `context`.

| Input | Tokens | Reduction from full project |
|---|---:|---:|
| Entire application | 472 | — |
| Entry point and context | 218 | 53.8% |
| Domain and context | 167 | 64.6% |
| Publication and context | 388 | 17.8% |

**English rerun.** The same [measurement procedure](../status-0.1.0.md) gives **461 tokens** for the complete example. Including JSON context, the entry point uses 218 tokens, the domain 163 and publication 381. The wording of the files changed. No improvement in the implementation was inferred from the difference. The [context lab](results.md) lets you vary the scale. End-to-end cost includes interpreting the request, asking questions, testing, correcting, verifying and maintaining the application. We still need a comparison with an equivalent implementation in Gleam.
