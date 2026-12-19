# Aiv architecture

**The first two diagrams describe Aiv 0.2.0-dev.2. The remaining three are proposed designs.** Follow chapter 42, revision 7, from compilation to a retry in one BEAM process. The later diagrams explore independent acceptance, durable recovery and incident investigation.

## 1. From source files to an executable

The Rust compiler checks the project before emitting Erlang. The sources define what the program tries to do. The manifest defines what each module may do. Verification uses both.

{{diagram1}}

- Importing `aiv/once/chapters` in the manifest selects a [built-in library](../../runtime/once.gleam). The [compiler](../../src/once.rs) requires an explicit `calls` list for each importer (`A010`) and rejects mixing this library with a raw store or grant for `chapters` (`A008`).
- `src/backend.rs` delegates type analysis to Gleam. Each generated library owns its opaque `Request` and `Receipt` types.
- `src/effects.rs` checks allowed operations and direct grants. It propagates the library’s declared effects through callers. The [runtime](../../runtime/aiv_rt.erl) checks actual revisions and request IDs during execution.

**What becomes available.** `check`, `context` and `inspect` all require the complete check to succeed. An error in an unrelated module can still block context. `src/runtime.rs` packages the program only when asked to build or run it. `build` keeps the artifact without starting the application. `run` compiles it in a temporary directory and runs it. See the [version inventory](status.md) and [Aiv Kit reference](../../README.md).

## 2. What each module may do

In [the intent example](../../examples/intent/aiv.toml), two modules call different operations in the same library. Switch views to see why a service with no direct grants can still cause a write.

{{diagram2}}

**Who chooses the target?** The [entry point](../../examples/intent/src/main.aivl) stages “The Threshold” at revision 7 and issues request `publish-1` for chapter 42. The [service](../../examples/intent/src/narrative/publish.aivl) can call only `chapters.commit(request)`. It receives no separate key or title to substitute.

**What happens on retry?** The first commit checks the staged revision and records the publication and receipt in one dictionary write. The same request retrieves the original result, even after a later edit. Reusing its ID for a different key or revision returns `Conflict`. A fresh ID for the same published revision returns `Duplicate` while that revision is current. The entry point compares both receipts and calls `confirm` to check the second against the original request and recorded result.

**Where the guarantee ends.** The example trusts the entry point, manifest and library. A mistake in the original request can still select chapter 43. The demo checks neither editorial approval nor the caller’s identity. All records disappear when the BEAM process exits.

Run `./bin/aivk inspect examples/intent --json` to compare grants and effects. In `./bin/aivk context narrative/publish examples/intent --json`, the sole available operation is `aiv/once/chapters.commit`. The [0.1.0 pilot](evaluation.md) predates this library.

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
