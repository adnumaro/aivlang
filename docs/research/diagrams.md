# Aiv architecture

**The first two diagrams describe Aiv 0.1.0. The remaining three are proposed designs.** Arrows represent dependencies, decisions or messages as indicated in each figure. All five use the publication of chapter 42, revision 7, as their example.

## 1. From source files to an executable

The Rust compiler checks the project before emitting Erlang. The sources define what the program tries to do. The manifest defines what each module may do. Verification uses both.

{{diagram1}}

**Where each decision happens.** `src/syntax.rs` adapts Aiv syntax and preserves the original contracts. `src/project.rs` checks imports, modules and cycles. `src/backend.rs` delegates type analysis to Gleam and supports emitting Erlang at a later stage. `src/effects.rs` checks calls and effects over the typed tree. This is where a query that writes through a helper fails with `E201`.

**What becomes available.** `check`, `context` and `inspect` all require the complete check to succeed. An error in an unrelated module can still block context. `src/runtime.rs` packages the program only when asked to build or run it. `build` keeps the artifact without starting the application. `run` compiles it in a temporary directory and runs it. See the [version inventory](status.md) and [Aiv Kit reference](../../README.md).

## 2. What each module may do

The `chapters` example has three application modules and uses two runtime modules. Each line in the diagram means “may call.” Each module card distinguishes permission to use primitives directly from possible effects of invoking its public operation.

{{diagram2}}

**The entry point illustrates the distinction.** `main.main` can print and request publication. Requesting publication brings reads and writes into its effect contract. It has no authority to call the store. In the [example manifest](language.md), `imports` restricts available modules, `calls` limits application operations and `grants` authorizes direct access to primitives.

In `narrative/publish`, the private query `is_published` may only read. The private function `publish` reads and may write. Store accesses go through `runtime/aiv_rt.erl` and use the BEAM process dictionary. The store disappears when the process exits. Keys are strings, so a service with write access could still store a membership instead of a chapter. The opaque `Reviewed` type protects construction and the example provides a prepared value. The demo does not count actual votes.

To compare the diagram with the binary, run `./bin/aivk inspect examples/chapters --json` from the Aivlang root and compare `modules` with `effects`.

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
