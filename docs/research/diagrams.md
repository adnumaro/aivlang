# Aiv architecture

**The first two diagrams describe Aiv 0.2.0-dev.1. The remaining three are proposed designs.** Follow chapter 42, revision 7, from compilation to publication. The later diagrams ask what it would take to verify a requirement, recover a lost response and investigate an incident.

## 1. From source files to an executable

The Rust compiler checks the project before emitting Erlang. The sources define what the program tries to do. The manifest defines what each module may do. Verification uses both.

{{diagram1}}

- `src/syntax.rs` preserves the contracts. `src/resources.rs` collects named stores from manifest imports and grants, then generates one module per store from the [store template](../../runtime/scoped_store.gleam). `src/project.rs` checks dependencies and cycles.
- `src/backend.rs` delegates type analysis to Gleam. Each store owns opaque `Key` and `Receipt` types. Passing a key from another store to `chapters.get` fails during type checking.
- `src/effects.rs` checks resolved calls against direct grants (`E301`) and propagates possible effects through callers. A query that writes through a helper exceeds its contract (`E201`).

**What becomes available.** `check`, `context` and `inspect` all require the complete check to succeed. An error in an unrelated module can still block context. `src/runtime.rs` packages the program only when asked to build or run it. `build` keeps the artifact without starting the application. `run` compiles it in a temporary directory and runs it. See the [version inventory](status.md) and [Aiv Kit reference](../../README.md).

## 2. What each module may do

In [the publishing example](../../examples/publishing/aiv.toml), follow the lines from `main` to application calls and runtime operations that can produce effects. The cards show pure store helpers inside their callers. Switch views to compare direct permissions with possible effects.

{{diagram2}}

**Who can write?** The [service](../../examples/publishing/src/narrative/publish.aivl) holds `Read<chapters>` and `Write<chapters>`. These grants also allow the source import of `aiv/store/chapters`. The domain and entry point need explicit manifest imports for the pure helpers. The entry point can call only one operation in another application module, `narrative/publish.run`. Its contract includes both store effects, even though its only grant is `Print`.

**What happened?** The domain supplies a reviewed sample. The service looks up `42:7`. On the first call, `chapters.put` writes “The Threshold” and returns a receipt containing the key and value. The entry point prints the title from that receipt. The second call finds the key and returns `AlreadyPublished` without writing.

**Where the guarantee ends.** The [runtime](../../runtime/aiv_rt.erl) addresses entries by resource and key in the BEAM process dictionary. The legacy `aiv/store` uses a separate namespace. A caller can still build a chapter key from the wrong string. The demo assumes editorial approval, performs a separate read and write, and loses the store when the process exits. The receipt alone cannot establish that the right revision was approved or that the write survived a restart.

Run `./bin/aivk inspect examples/publishing --json` to compare module grants with function effects. In `./bin/aivk context main examples/publishing --json`, look for `value` among the available store operations. Neither `get` nor `put` is available to `main`. The [0.1.0 pilot](evaluation.md) measured programs using the legacy store. Its results predate scoped grants and receipts.

## 3. From a sentence to autonomous delivery

**Proposed goal.** Product engineering expresses intent and resolves ambiguities with examples. The AI produces the changes. Acceptance compares the result with a baseline that the change under evaluation cannot rewrite. The two branches meet again at evaluation time.

{{diagram3}}

“Publish with two approvals” could mean that the second approval triggers publication or enables a button. The [example specification](specification.md) adopts the second reading. The evaluator prepares two approvals and omits the editor's request. If the chapter becomes public, the evaluator provides a counterexample for the AI to fix. Changing the test to allow automatic publication would require a new product decision.

A recoverable error permits another attempt within budget. An incompatible policy, material ambiguity or exhausted limit stops the affected part. Delivery advances only as far as authorization allows. Two agents can share a misunderstanding, so the text, decisions and independent observations must remain available.

## 4. What happens when the response is lost

**Proposed protocol.** Request `r17` identifies a single intent. The first call commits publication and records the notification in one atomic operation. The client never receives the response. The second attempt recovers the outcome without publishing again.

{{diagram4}}

Permission to query the response must remain valid. The service verifies the project, requester and original inputs before returning an existing receipt. If someone reuses the same key with different content, the service rejects that reuse. If two distinct requests race, the condition on the revision and its state must prevent two commits.

The [acceptance trial](scenario.md) reproduces the sequence in memory. The [lab](results.md) separately checks races and interruptions with SQLite. Neither demonstrates delivery of a message to a follower. Delivery needs its own duplicate policy and evidence from the provider.

## 5. From an incident back to the requirement

**Proposed observability.** A request may span several traces. An incident investigation would use the map for the deployed version and authorized correlation identifiers. Changing a rule would follow those same links in the opposite direction.

{{diagram5}}

Two success responses on a repeated request cannot establish how many publications exist. Check the revision's commit record. When access or coverage is missing, the answer remains unverified. A trace omitted by sampling also cannot prove that the change never happened.

The [interactive incident walkthrough](observability.md) lets you remove access to evidence and see how the explanation changes. The AI can use the case to build a regression test with synthetic data. Diagnosis does not require exporting the chapter text or follower identities.
