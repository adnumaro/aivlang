# Aiv architecture

**Diagrams 1, 2, 6, 7 and 8 describe Aiv 0.2.0-dev.11. Diagrams 3 through 5 are proposed designs.** Follow chapter 42, revision 7, from compilation to a retry on one BEAM node. The later diagrams explore independent acceptance, durable recovery and incident investigation. The [durable trial diagram](delivery.md) shows which parts have been exercised in a local host.

## 1. From source files to an executable

Kit checks the project before emitting Erlang. The [independent frontend](native.md) can also compile a single transition to a checked native function. The sources define what the program tries to do. The manifest defines what each module may do. Verification uses both. In edition 3 the [layout pass](../../src/case_layout.rs) fixes arm boundaries before parsing. The [input pass](../../src/inputs.rs) binds approved types on the untyped tree and checks nominal identity again on the typed tree.

{{diagram1}}

- Importing `aiv/once/chapters` in the manifest selects a [built-in library](../../runtime/once.gleam). The [compiler](../../src/once.rs) requires an explicit `calls` list for each importer (`A010`) and rejects mixing this library with a raw store or grant for `chapters` (`A008`).
- [Aiv core](../../core/README.md) provides the parser, type checker and Erlang generator. Each generated library owns its opaque `Request` and `Receipt` types.
- `src/effects.rs` checks allowed operations and direct grants. It propagates the library’s declared effects through callers. The [runtime](../../runtime/aiv_rt.erl) checks actual revisions and request IDs during execution.
- The [linker](../../runtime/package.escript) starts with every application module, follows BEAM imports and preserves required OTP callbacks. The reservation archive fell from five modules to three. An identity worker with redundant grants fell from thirteen to two. The [package tests](../../tests/package.rs) inspect the archives and execute extracted code. The observer in the [pilot](lab/pilot/run.py) explicitly links its seed operation even when a submission never writes.

**What becomes available.** `context` and `inspect` need a valid project. An unrelated error can still block them. For a supported arithmetic grouping error, `suggest` rechecks the project with candidate edits in memory. It returns JSON edits only if the whole project passes. `aivk build` and `aivk run` package an application. `aivc build` compiles a pure transition. `ticket` and `compose` exchange checked changes without modifying the project. See the [command reference](language.md) for examples.

## 2. What each module may do

In [the intent example](../../examples/intent/aiv.toml), two modules call different operations in the same library. Switch views to see why a service with no direct grants can still cause a write.

{{diagram2}}

**Who chooses the target?** The [entry point](../../examples/intent/src/main.aivl) stages “The Threshold” at revision 7 and issues request `publish-1` for chapter 42. The [service](../../examples/intent/src/narrative/publish.aivl) can call only `chapters.commit(request)`. It receives no separate key or title to substitute.

**What happens on retry?** The first commit checks the current revision and records the publication and receipt together. The same request retrieves the original result even after a later edit. Reusing its ID for a different target returns `Conflict`. A fresh ID for an already published current revision returns `Duplicate`. The entry point compares both receipts and calls `confirm` to check the second against the request and ledger.

**Who coordinates concurrent calls?** In 0.2.0-dev.2 each caller had a private ledger. In this version a single `gen_server` orders ledger operations across all callers on the node. It needs OTP 28.4 or newer. The [concurrency test](../../tests/intent.rs) traces the owner’s dictionary writes and confirms that 16 simultaneous requests with distinct IDs for one revision produce one publication.

**Where the guarantee ends.** The example trusts the issuer, manifest and library. The issuer could still choose chapter 43. The demo checks neither editorial approval nor caller identity. If the owner dies, later ledger calls exit with `aiv_once_unavailable` until the VM restarts. A new VM has no records from previous runs.

**Check the diagram.** Run `./bin/aivk context narrative/publish examples/intent --types --json` to see the service’s only operation, the six failure variants and the two opaque types. Run `AIV_TRACE=1 ./bin/aivk run examples/intent` to see the applied and replayed commits on standard error. The [0.1.0 pilot](evaluation.md) predates this library.

## 3. From a sentence to autonomous delivery

**Proposed goal.** Product engineering expresses intent and resolves ambiguities with examples. The AI produces the changes. Acceptance compares the result with a baseline that the change under evaluation cannot rewrite. The two branches meet again at evaluation time.

{{diagram3}}

“Publish with two approvals” could mean that the second approval triggers publication or enables a button. The [example specification](specification.md) adopts the second reading. The evaluator prepares two approvals and omits the editor's request. If the chapter becomes public, the evaluator provides a counterexample for the AI to fix. Changing the test to allow automatic publication would require a new product decision.

A recoverable error permits another attempt within budget. An incompatible policy, material ambiguity or exhausted limit stops the affected part. Delivery advances only as far as authorization allows. Two agents can share a misunderstanding, so the text, decisions and independent observations must remain available.

## 4. What happens when the response is lost

**Proposed durable protocol.** Request `r17` identifies a single intent. The first call commits publication and records a pending notification in one atomic operation. The client never receives the response. The second attempt recovers the outcome without publishing again. The current in-memory library has no notification queue or restart recovery.

{{diagram4}}

Permission to query the response must remain valid. The service verifies the project, requester and original inputs before returning an existing receipt. If someone reuses the same key with different content, the service rejects that reuse. If two distinct requests race, the condition on the revision and its state must prevent two commits.

The [acceptance trial](scenario.md) reproduces the sequence in memory. The [lab](results.md) separately checks races and interruptions with SQLite. Neither demonstrates delivery of a message to a follower. Delivery needs its own duplicate policy and evidence from the provider.

## 5. From an incident back to the requirement

**Proposed observability.** The current `AIV_TRACE=1` events report ledger outcomes without request IDs. Connecting one incident to a requirement would also take authorized correlation identifiers and a map for the deployed version. A request may span several traces.

{{diagram5}}

Two success responses on a repeated request cannot establish how many publications exist. Check the revision's commit record. When access or coverage is missing, the answer remains unverified. A trace omitted by sampling also cannot prove that the change never happened.

The [interactive incident walkthrough](observability.md) lets you remove access to evidence and see how the explanation changes. The AI can use the case to build a regression test with synthetic data. Diagnosis does not require exporting the chapter text or follower identities.

## 6. The implemented local transaction

The [service trial](service.md) uses the code below the Aiv type checker. Its receipt and domain rows share one SQLite database. This covers the local part of diagram 4. Notification delivery and a distributed receipt log remain outside the boundary.

{{diagram6}}

The host must authenticate every caller before submission, including a retry. The Aiv vote cannot protect against a host that binds the wrong operation. See the [fault harness](../../bench/service/recovery.py) for actual stopped workers, racing clients and process deaths.

## 7. From contracts to a running service

{{diagram7}}

[Typed infrastructure](infra.md) starts at declarations in the application. The same generator accepts Aiv or checked Gleam. The compiler knows which columns exist. It cannot determine whether a secret should be visible. Check example outputs against a product-owned reference.

## 8. Teaching an author and checking a proposed change

{{diagram8}}

The [lesson selector](topics.md) reproduces the checked fragments. The [edition 3 reference](equations.md) describes the checked operations. In the [author study](luna.md) the outside observer detected acceptance of an explicitly null reserve. A compiler check alone had accepted both incorrect programs.

The [sigil example](../../examples/sigils/src/main.aivl) shows why the compiler and observer occupy different positions. A declared Trace authorizes instrumentation. The event appears only after an evaluated expression returns and only when tracing is enabled. It cannot prove a durable commit. Reading a language lesson is optional.
