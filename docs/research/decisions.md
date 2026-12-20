# Design decisions and open questions

This page distinguishes product direction, mechanisms under evaluation and technical choices through Aiv 0.2.0-dev.11. The record explains why a feature enters the language, stays in a library or is rejected.

## Product direction

| Decision | Rationale | When to revisit |
|---|---|---|
| Specify the product in natural language | The person who understands the problem describes the outcomes they need | Requiring code, formal contracts or compiler instructions to complete a task indicates an interface gap |
| Give the AI all programming work | Success means a verified, maintainable delivery | Record each manual intervention and why it was necessary |
| Preserve the original intent | A formal translation can change the request | When an example contradicts a sentence, show the difference before applying the decision |
| Discover and classify edge cases | Omissions in the text grant no authority | Review repeated questions and incidents caused by assumptions |
| Design observability with the operation | An apparently correct state can hide an incorrect effect | Mark any obligation without independent evidence as unverified |

## Engineering proposals

**Keep Aiv core in the workspace.** The [core crates](../../compiler/README.md) provide the shared checker and the independent compiler for closed transitions. Aiv owns the implementation and tests. The original revision remains available for attribution and comparison. A structural compiler change must justify its cost against an equivalent library. The [prior art review](prior-art.md) identifies techniques we can reuse.

**Separate intent from editing permissions.** The AI can propose new conditions. A proposal cannot itself change the baseline that judges it. An evaluator must receive the original policy and expectations outside the editable area. For sensitive operations, check current authorization again at execution time.

**Generate only what the contract determines.** Directory layout depends on the profile. At a minimum, each promised result needs an authorized path, the program must follow that path and a test must be able to expose a faulty adapter. A compiler cannot infer independently whether a business accepts a duplicate payment or lost data.

**Bound autonomous repair.** A compilation failure allows further edits under the same authorization. A product contradiction, exhausted budget or incompatible provider stops that part of the work. An incident involving external effects requires checking state before retrying or compensating. Rolling back a version cannot undo a dispatch or charge.

## Why try named stores in 0.2.0-dev.1?

**Decision.** Implement the smallest enforceable resource boundary in a preview. Keep the receipt in the [generated store library](../../packages/core/scoped_store.gleam). The [eight admission questions](principles.md) still leave two experiments open.

| Question | Evidence and decision |
|---|---|
| Which failure? | A single string redirected a chapter write to a membership key without changing the old effect report. The program still announced success twice. |
| Which guarantee? | The [new program](../../examples/publishing/) can publish through a service. A chapter grant cannot write memberships. A wrong chapter in the same store still passes. |
| How can the AI repair it? | For `T001`, use the key supplied by the reviewed chapter. For `E301`, call the permitted service. For `E201`, follow the reported call path. Preserve the approved policy. |
| What is derivable? | From a declared store the compiler generates its module, types and isolated address. Product engineering decides the permitted store, request identity and retry behavior. |
| Why involve the compiler? | Gleam can hide constructors. Wrapping a shared string store alone still leaves direct callers with broad write access. Compare with a protected Gleam library and the same external checker before committing to this syntax. |
| What does it cost? | A named grant implies the module permission. Source code still names the resource in public effects. Net token, compilation, runtime and repair costs are unmeasured. |
| Who verifies it? | The compiler checks grants and nominal types. [BEAM tests](../../tools/cli/tests/resources.rs) read back independent values. The receipt records one past write. A separate observer must check which request was fulfilled and how often. |
| How can it evolve? | Keep unscoped storage isolated for existing programs. Replay the [original submissions](evaluation.md) unchanged. Prefer an equivalent library if it provides the same guarantees at equal or lower total cost. |

## How to bind intent to execution in 0.2.0-dev.2

**Decision.** Add an optional generated library, `aiv/once/<store>`. Keep the grammar, types of effects and manifest fields unchanged. The issuer chooses the target, expected revision and request ID. The service receives one opaque request. The runtime alone resolves the value and writes the publication.

| Alternative | Trade-off |
|---|---|
| Repeat the key in a read and a write, then compare receipts | The previous [42 → 43 counterexample](status.md) still compiles. Detecting the discrepancy after the write is too late. |
| Require annotations proving that two expressions identify the same target | More information to maintain in source. Neither static equality nor a fresh read by the caller establishes the revision at commit time. |
| Pass an opaque request through a restricted library | Uses existing call permissions to prevent retargeting. The library must guard the write, remember successful requests and validate receipts. |

| Admission question | Decision and evidence |
|---|---|
| Which problem and who experiences it? | An editor may get success for the wrong chapter or repeat an action after losing the response. |
| Which guarantee? | The demo service cannot choose a second target. A trusted issuer could still choose the wrong one, or pass multiple requests to a different service. The compiler does not prove that a call happened. |
| How can the AI repair it? | `A010` identifies the forbidden call and permitted operation. Pass the original request to `commit`. On `Stale`, obtain a new review. On a lost response, retry the same request. |
| Which decisions belong to product engineering? | Product engineering chooses what identifies a request and when a revision needs fresh approval. The library derives the target and staged value from that approved input. |
| Why a library? | Existing opaque types and call lists express the boundary. The compiler instantiates a library, requires explicit calls for it and rejects mixing raw access with the same resource. There is no new declaration syntax. |
| What does it cost? | [Measured inputs](evaluation.md) shrink for the service and grow at the entry point. Successful IDs and values occupy memory until process exit. End-to-end AI cost remains open. |
| Who verifies execution? | The runtime records the change and receipt together. The caller confirms the result against its original request. A [BEAM observer](../../tools/cli/tests/intent.rs) checks the physical writes. Production verification remains open. |
| How can this evolve? | Keep existing stores and examples intact. Evaluate a durable adapter and an equivalent protected Gleam library before introducing more compiler rules. |

## Questions that shape the next versions

| Question | Decisive test | Consequence |
|---|---|---|
| Does an opaque type suffice for confirmations? | Exchange receipts from different requests and repeat the legitimate attempt | Keep the library if it prevents misuse at the same cost |
| What does the tool contribute to the AI? | Repeat held-out tasks under identical permissions with and without goal-specific context | Keep it if it reduces cost per correct task without sacrificing reliability |
| Is obligation analysis affordable? | Measure time, memory and valid programs rejected as module count grows | Reduce scope before introducing an impractical general check |
| Can the system recover from an incident without technical intervention? | Lose a response and revoke permission during recovery | Separate the historical outcome, current access and available safe action |
| What does observation cost? | Compare latency, memory and signal loss under equivalent load | Move work off critical paths or change providers |

## How this guide evolves

Each product change should update the original sentence, accepted and rejected examples, affected rules and verification procedure. Record the rationale and effective version. A new decision preserves earlier history. When an executable example changes, repeat the trial and update its evidence.

The December 19, 2026 edition brings together the comparative study, the 0.1.0 pilot, the scoped store preview and the autonomous development proposal. The [research index](README.md) preserves the initial study for context. The [roadmap](roadmap.md) is the current reference for implementation priorities.

The [change log](changelog.md) links each language revision to its tests. The [handoff guide](handoff.md) describes how to maintain one product reference. Our sources and data, including editable chapters, are in the [built-in archive](archive.md). Only external research destinations require connectivity.

## What belongs in 0.2.0-dev.3?

The [six-language trials](benchmarks.md) and [implementation reference](language.md) answer the eight admission questions. No grammar change passed this review.

| Question | Decision |
|---|---|
| What broke? | Agents wrote invalid groups, saw no information for a type-only module and hand-built indexes. Independent callers could previously publish the same revision in separate processes. |
| What is enforced? | Checked edits must compile, opaque constructors stay hidden, dictionary keys share a type and only one caller can record a revision. A valid program can still choose a poor algorithm or issue the wrong request. |
| What can an agent do? | Inspect public variants on request, apply byte-checked edits, choose a keyed collection and distinguish a duplicate from a replay. See the [failure cases](../../tools/cli/tests/intent.rs). |
| Who decides? | The parser identifies invalid delimiters. The product specifies identity, visibility, acceptable latency and retry semantics. The compiler cannot pick a safe retention period or a business key. |
| Where does it belong? | Type context and edit suggestions live in Kit. Dictionaries and retry behavior live in libraries and their trusted runtime. The core retains typed effect analysis. |
| What did it cost? | A richer context costs extra only on request. The first hand-built index grew with history. Three new submissions per language used a shared library. The single owner adds coordination and retains all successful IDs. |
| Who checks? | Independent reference functions compare observations. The owner emits local evidence. Missing evidence, a failed owner or an unverified external write must never count as a confirmed delivery. |
| How can it change? | Retain original failures as controls. Keep the paired library in Gleam. Revisit the owner after durable recovery and parallel-key trials. Drop separate syntax if a matched Gleam kit provides equal protection at equal or lower total cost. |

## 0.2.0-dev.4 · Separate the verifier from syntax

The local core remains the maintained implementation of analysis and the existing Aiv compiler. We will use checked Gleam as the baseline for new trials. The original delivery cost and [paired results](delivery.md) weigh against requiring a separate language. The following is the admission decision for this preview.

| Question | Decision |
|---|---|
| What broke? | Known drafts failed on grouping. Authors repeated retry code. Whole modules exposed unrelated operations. A plausible reply concealed missing writes. |
| What is enforced? | Checked edits preserve boundaries and reachable effect sets. Flow steps are named and pure. A separate observer checks committed state. No static rule proves the chosen branch runs. |
| What can an agent do? | Submit just a body for a fixed operation or use four pure functions for an ordered workflow. Keep ordinary expressions and braces available. |
| Who decides? | The owner chooses identity, authorization, error order and retention. The library handles replay and versions. The runner owns policy, storage, acceptance and budgets. |
| Where does it belong? | Use the same typed checker on stock Gleam, the same workflow library and a separate durable host. Keep grouping opt-in for research only. |
| What did it cost? | Aiv source fell 29.9% in the new comparison, visible text 6.6%. Sending all types reduced context savings. Flow sometimes ran slower. A fork needs continuing compatibility work. |
| Who checks? | Independent reference authors, artifact checks, database reads and interrupted processes detect failures in this corpus. Enforced isolation and external review are outstanding. |
| How can it change? | Preserve edition 1 and checked brace suggestions. Promote no new syntax without a protected advantage. Retain the verifier if ordinary Gleam matches the results. |

## 0.2.0-dev.5 · Teach operations, compose edits and compile closed transfers

The broad grammar hold still applies to general application code. The [transfer replay](../../bench/transfers/README.md) isolated repeated work and the [later trial](teaching.md) tested the exception against guided controls. The experimental form is explicit and reversible. Both profiles now have the same editing tools.

| Question | Admission decision |
|---|---|
| What broke? | Agents guessed delimiters and conditions. Transfers repeated balances, state copying and error returns. Even a well-typed transfer sent units to the wrong destination. Separate authors can invalidate another edit. |
| What is enforced? | Checked names and expressions, distinct balances, equal debit and credit, unchanged state on reported failure, optionally fixed quantity and routing. A composition checks the same base, exact operation set, scope and reachable effects. Native arithmetic rejects overflow. |
| What can an agent do? | Request one compiler card, return one body, learn from a specific error and exhibit a difference between two candidate transitions. Agents can hand off separate bodies without preparing file patches. |
| Who decides? | The controller chooses the assignment, accepts a policy and owns evaluation. The author chooses domain conditions and precedence. The compiler constructs the tuple, performs the movement and stages updates. |
| Where does it belong? | General edits stay in Kit. The [independent transition frontend](../../compiler/transition/src/lib.rs) has one typed plan. Its native and BEAM emitters have different integer domains. Concurrency, recovery and acceptance stay in the host or runner. |
| What did it cost? | On two selected transfers, guided rules cost 916 visible tokens versus 1,154 for ordinary guided Aiv. The system also needs policy, a new parser, a second emitter, a build tool, checks and supervision. Native timings exclude I/O and storage. |
| Who checks? | Independent reference functions, proposed edits checked singly and jointly, generated programs, full-output comparisons, overflow controls and an ordered stream replay. Test sets are public. No result grants authority to deploy. |
| How can it change? | Keep checked Gleam and ordinary Aiv available. Drop the extra grammar when an equally equipped library matches end-to-end results. Hold a general-purpose compiler rewrite until another shape and a complete application demonstrate a gain. |

## 0.2.0-dev.6 · A pure service boundary with a durable host

Keep general application syntax stable. Recognize two additional entry signatures by their checked types. The [service experiment](service.md) records the current decision against the eight [admission questions](principles.md).

| Question | Decision and evidence |
|---|---|
| Problem | A lost publication reply can trigger duplicate work. A draft can also redirect the write by returning a replacement payload. |
| Scope | The transaction returns only a decision. A replacement payload fails type checking. Approving insufficient stock still compiles. |
| Repair | A009 describes the three possible entries. Aiv reports indirect effects through E201. Teaching supplies the actual constructor alias and JSON field types. |
| Derivation | Derive the pipe from nominal types and prune runtime exports from actual BEAM imports. The issuer still chooses authority, intent and retry identity. |
| Alternative | The same Decision library in stock Gleam rejects a replacement payload. Checked Gleam enforces purity too. In four private projects the same host passed the same tests after a mechanical port. Rule token counts were identical. |
| Cost | A shorter signature list removed 140 visible tokens in one task. Include the reply, IPC, adapter code and writer serialization in the evaluation. No provider billing data was obtained. |
| Verification | Check a live worker, inspect committed rows and receipts independently, interrupt both sides of commit, and replay the recorded responses. An observer failure cannot revoke a write. |
| Evolution | Keep console programs unchanged. Retain the host as an experiment. If configured Gleam matches useful checks and total change cost, keep the library and remove language-specific machinery where possible. |

## 0.2.0-dev.7 · Generate the local service infrastructure

[Contract generation](infra.md) is optional. Use the same files on both sides of the language comparison.

| Question | Decision and evidence |
|---|---|
| Problem | A renamed column, a wrong relation or a new worker result can silently disagree with hand-written SQL and HTTP dispatch. Reimports can accidentally clear tables added by another component. |
| Scope | Reject unresolved names, incompatible keys, illegal field conversions and ambiguous adapter names. A declared public field can still contain private information. Validate real worker JSON at the boundary. |
| Repair | I000–I006 identify a file and failed declaration. Correct the contract, run the checker and replay the failing example. Rebuild before loading stale output. |
| Derivation | Derive SQL, row binding, bounded public views and revision guards from explicit roles and types. Product owners choose visibility, ownership, stable identity, conflict policy and accepted inputs. |
| Alternative | The same generator works with checked Gleam. Hand-written Python plus SQLite needs no compiler extension. A query library alone does not bind worker results or import ownership. |
| Cost | Count the complete application, emitted code and shared runtime separately. One service saves fewer source tokens than the new tooling costs. Smaller submissions alone do not measure total model use. |
| Verification | Run a standalone notebook, malformed contracts, first drafts, data round trips and forced rollbacks. Repeat the larger application's HTTP, revision, concurrent writer and interruption trials on independent copies. |
| Evolution | Keep current programs and the direct worker protocol unchanged. Require additional applications and a timed independent edit before adding a new contract family. Retain the generator as shared tooling if both languages keep matching. |

## 0.2.0-dev.8 · Edition 3 and bounded lessons

The dev.4 baseline applies to its frozen tasks. Use an end-to-end author and maintenance trial to evaluate new language decisions. Source compatibility with another grammar is no longer an admission criterion.

| Question | Decision and evidence |
|---|---|
| Problem | Repeated declarations and ambiguous combinations cost model tokens. The earlier JSON projection erased field presence. |
| Scope | Derive visibility, types and allowed imports. Reject undeclared effects, dangling properties, incomplete decision rows and signature drift during a scoped edit. Keep a valid ordinary module available. |
| Repair | Use P003 for malformed equations, D001 for broken intent references, C008 for type drift and T001 for invalid values. Add narrow compiler hints for observed errors. |
| Derivation | Generate type and usage facts. Require the product owner to supply intent. A direct call cannot establish execution. |
| Alternative | A better card alone can reduce errors. Keep explicit calls and test smaller teaching subsets before adding more symbols. |
| Cost | Three project-mode examples saved 42 tokens including manifests. In [the Luna trial](luna.md) Aiv required more text per complete delivery than either control. |
| Verification | Check BEAM behavior, static rejection, exact positions, authorized replacements, a service migration and independent edits. Test missing and null separately. |
| Evolution | Keep editions 1 and 2. Prefer the smallest grammar that improves complete delivery including repairs. Retire presentation variants that repeatedly confuse models. |

## 0.2.0-dev.9 · Focus and compact data

| Question | Decision and evidence |
|---|---|
| Problem | Unfamiliar authors copy boilerplate and confuse JSON readers with constructors. |
| Scope | Use ordered guards for Boolean tests, exhaustive patterns for alternatives and recursion for repetition. Keep a single ordered index of teaching examples. |
| Repair | Reject duplicate keys, invalid paths and typed fallback errors with P004. Reject unresolved JSON field types with T003. Invalid lesson selectors return no partial result. |
| Derivation | Lower data syntax to the approved JSON interface. Preserve call identities for checks while hiding synthetic operations from scoped prompts. |
| Alternative | Teach explicit conversion functions. They remain available, including for dynamic keys. Keep full API cards behind `--reference`. |
| Cost | The example data worker falls from 33 to 14 source tokens. Whole-task costs including incorrect submissions are [model dependent](topics.md). |
| Verification | Run compiler tests, compare explicit and compact outputs, replay both author tasks, account separately for selector commands and include every failed session. |
| Evolution | Keep the shorthand experimental. Require unseen tasks and metering before preferring it. Delay new control-flow keywords until the existing forms show an unmet need. |

## 0.2.0-dev.10 · Input contracts, returns and observation

| Question | Decision and evidence |
|---|---|
| Problem | Agents can infer the right response and still choose a rejected spelling. Inputs of the same shape can represent different domains. |
| Scope | Keep one equation syntax. Require the concrete receiver type for record access when inference cannot identify it. Use nominal IDs for principals. |
| Repair | T001 rejects mismatched records and mixed result branches. P005 explains malformed sigils. A002, E301 and E201 protect I/O. |
| Derivation | Infer the last expression type. Normalize Boolean literals in equations, preserve bound names, and generate static trace sites. |
| Alternative | An extra hash and arrow do not resolve record identity. Explicit Error construction and console calls remain valid. |
| Cost | [Six follow-up edits](topics.md) cost three more median visible tokens using sigils. Do not promise cheaper generation. |
| Verification | Check 16 invalid input edits, duplicate votes, implicit Nil, redaction, single evaluation, the full original reading submissions and an independent follow-up task. |
| Evolution | Keep sigils experimental. Measure whether checked error codes prevent mistakes before expanding shorthand. Test trace overhead separately. |

## 0.2.0-dev.11 · Input identity and case boundaries

| Question | Decision and evidence |
|---|---|
| Problem | Repeating nominal annotations costs context. Guessing from field labels could select a different record. Authors also repeat delimiters on nested matches. |
| Scope | Fix nominal identity even for unused arguments. Delimit arms by alignment and check coverage. Valid but incorrect priorities can still pass. |
| Repair | Use D002 for contract conflicts, T001 for argument values, A002 for missing grants and P006 for misaligned rows. Ask `describe --signature` or `teach --matching`. |
| Derivation | Take parameter order from a trusted policy. Infer returns from code. Keep the subject explicit and bind each arm to a single expression. |
| Alternative | Inline annotations and braced matches stay valid. A type block inside an editable body would blur ownership and cost 92 tokens on one private operation versus 70 for a typed decision. Existing decision rows eliminate a Boolean-only match. A library cannot enforce indentation or bind source parameter names. |
| Cost | [Twelve Luna attempts](topics.md) show lower median visible text for both changes. Introducing the input manifest costs more than one repeated header edit saves. No billing or speed advantage established. |
| Verification | Switch the headers while keeping each body fixed. Check negative calls, malformed layout, typed interfaces, effects, outputs, source spans and recovery. Keep the post-hoc dependency repair separate. |
| Evolution | Keep both features opt-in. Prefer inline constraints for simple cases. Reconsider layout if moved branches escape tests. Evaluate a focused callable inventory before extending the grammar. |
