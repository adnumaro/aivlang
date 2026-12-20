# How we arrived at Aiv

We began by trying to prevent a web module from writing directly to a store. That exposed a second problem. A program can respect the architecture and report “published” without publishing anything. The distinction between **having permission to act and being able to prove the outcome** explains how the project evolved.

This timeline reconstructs the documented milestones through Aiv 0.2.0-dev.11. Their order explains the decisions and their rationale. The trials that followed the first successful build still belong to the same experimental stage.

## 1. Checking architecture outside Gleam

**Earlier prototype.** The [standalone Gleam example](precursor/README.md) modeled publication with seven modules, in-memory snapshots and an opaque permission. The simulated web entry point was only supposed to invoke the publishing service. A Rust checker compared actual imports with the [module policy](precursor/architecture.toml). Invoking the Gleam compiler directly bypassed this extra check.

The [trial log](precursor/results.txt) preserves the publication result and nine runtime checks. A second series introduced ten deliberate changes. The architecture checker rejected five, Gleam caught four and the BEAM test exposed the last one. Incorrectly accepting revision 6 instead of 7 satisfied both the types and module boundaries.

Two [additional tests](precursor/EFFECTS.md) showed that a module could pass functions from other modules in a tuple and that one permission and the same snapshot could produce two successful results. The second trial used immutable in-memory values. What would happen with concurrent writers operating on persistent data remained unproven.

**Decision.** Distinguish what can be imported, which operation can be invoked, which effects it can produce and who holds the resource needed to execute it. Integrate the check into the normal build. The initial proposal for consumable permissions and captures remains open.

## 2. From prototype to our own compiler

**Implemented.** We chose **Aiv** for the language, **Aivlang** for the project and **Aiv Kit** for the tool. The command is `aivk`, source files use `.aivl` and the policy lives in `aiv.toml`. The [naming study](../naming/README.md) documents alternatives, existing uses and the limits of the search. Choosing the name does not establish exclusive commercial rights.

The [Rust project](../../Cargo.toml) pinned Gleam 1.19.2 as a dependency to reuse its type system and Erlang code generation. We added `pure`, `query` and `command` declarations and contracts for `fn`. The compiler traverses the typed tree, checks permissions and propagates the effects of calls. It rejects function transfers it cannot yet verify. The [0.1.0 status report](status.md) records 7 unit tests, 20 CLI tests and 3 BEAM tests passing locally.

We reduced the [Aiv example](language.md) to three modules to isolate the language guarantees. The sample comes pre-reviewed and the process owns the store. The earlier prototype modeled simulated sessions and revocations that this application omits. Neither example demonstrates production user authorization.

## 3. Testing whether a fixed structure simplifies the work

**Compiler trial.** The [comparison of six variants](../architecture-by-goal.md) started at 472 tokens in the original Spanish revision across source files and policy. Splitting folders raised the total to 483. Exposing the revision constructor lowered it to 433 but allowed a caller to fabricate a revision. Protecting construction in an additional module raised the total to 535. Deriving policy from authorized operations reduced the total to 434 in this case.

**Design decision.** Test organizational profiles and preserve opacity. A folder may restrict a role. Moving a file must never grant it authority. The `[uses]` shorthand and mandatory folders belong to the experiment. The compiler in that release still reads the standard manifest.

## 4. Testing the hypotheses against other problems

The [comparative research](README.md) extended the analysis to functional programming, operating systems, distributed data, interfaces, games, extended reality and scientific computing. A publication request may need durable recovery. A search result for a closed screen may need to be discarded. Both cases require checking identity and validity at the moment of action.

| Evidence | Result | Implication |
|---|---|---|
| [Context for eight synthetic projects](lab/context.json) | With 1,024 helpers, 49 JSON tokens when authorizing one function and 18,487 when authorizing all of them. An unrelated error blocked the context query | Separate permissions, information selection and recompilation scope. Savings per task remain unmeasured |
| [Two programs with the same effect report](lab/confirmation.json) | The denied branch returned opposite results | Investigate what evidence each outcome requires |
| [Simulated computation reports](lab/reports.json) | An opaque type prevented bypassing the rule. An incorrect rule compiled | Test the acceptance criterion from outside the function |
| [Protocol model](lab/protocols.json) | Rejected 11 of 14 paths and accepted a loop that retained an image | Distinguish outcome validity from guaranteed termination |
| [Screen model](interaction.md) | Checking the view before queuing was insufficient in four of twelve orderings | Revalidate when applying the result |

The [SQLite reference](results.md) tested twenty races between two participants and controlled interruptions. In that model the record counter advances from 7 to 8 at commit. In the later [acceptance trial](scenario.md), the 7 on the receipt identifies the editorial revision. These are separate models. Aiv 0.1.0 still stores data in memory.

## 5. Changing the measure of success

**Product direction.** The goal evolved from assisting with edits to handling the entire development process from a [natural-language specification](specification.md). The product engineer decides visible outcomes. The AI takes responsibility for implementation, verification and maintenance within bounded authority. The relevant cost includes reading, failed attempts and repairs.

**What we tested.** The [Python evaluator](lab/acceptance.py) read one formalized case from the document and added eleven variants. Observing responses alone caught eight of thirteen deliberate defects. Adding checks for changes, notifications, recipients and receipts exposed the remaining five. The same author wrote this sequential model and its expectations. The model does not interpret the text automatically. The [observability design](observability.md) explores how to preserve independent evidence in a real product.

**Continuity.** This guide brings the research together with the technical reference, history and [roadmap](roadmap.md). Historical alternatives explain our decisions. To decide what to build next, compare them with the [decision record](decisions.md) and the status of the relevant release.

## 0.2.0-dev.1 · A boundary between stores

The [first paired pilot](evaluation.md) tied on all three tasks. We deferred a broader comparison to implement a distinction missing from both the old contract and the old runtime. A chapter operation could write `"membership:42"` and announce success twice. The [new example](../../examples/publishing/) keeps its chapter key and its write receipt separate from those of every other store. The [resource tests](../../tools/cli/tests/resources.rs) cover static rejection and independent values for the same ID in three stores. A [wrong chapter within one store](status.md) still passes. The syntax remains experimental.

## 0.2.0-dev.2 · From resource to request

The [earlier example](../../examples/publishing/) allowed an accidental write to chapter 43 after reading chapter 42. The [new service](../../examples/intent/src/narrative/publish.aivl) receives an opaque request and can call only `commit`. Its caller supplies the target once and checks the result. The [library](../../packages/core/once.gleam) adds no syntax. The [runtime observer](../../tools/cli/tests/intent.rs) traced actual writes during retries, conflicts and later edits. The [token comparison](evaluation.md) found a smaller service and a larger entry point context. The manifest, issuing code and draft remain trusted.

## 0.2.0-dev.3 · Test the implementation against alternatives

The parser, type checker and generator moved into [Aiv core](../../compiler/README.md). One in-memory owner now arbitrates conditional writes across callers. The [comparisons](benchmarks.md) exposed missing type context, repeated grouping errors and handwritten indexes. The first two led to optional Kit commands. The last led to a [typed dictionary](../../packages/collections/dict.gleam) tested with both Aiv and Gleam. None required new syntax.

## Where to make changes to the language

| Change | Files to review together | Required verification |
|---|---|---|
| Declaration or contract | [Syntax](../../tools/cli/src/syntax.rs), [known effects and diagnostics](../../tools/cli/src/main.rs), [effect analysis](../../tools/cli/src/effects.rs) | One valid declaration, one invalid declaration and correct source positions across comments and Unicode text |
| Modules and permissions | [Project loading](../../tools/cli/src/project.rs), [example policy](../../examples/intent/aiv.toml), [context](../../tools/cli/src/context.rs) and effect analysis | An allowed operation, a prohibited attempt through an alias and agreement between the displayed context and what compiles |
| Conditional operations | [Library contract](../../tools/cli/src/once.rs), [opaque values](../../packages/core/once.gleam), [runtime](../../runtime/beam/aiv_rt.erl) and [observer](../../tools/cli/tests/intent.rs) | Deny reissuance in the service, compare receipts and trace writes for new, stale and repeated requests |
| Types and code generation | [Aiv core integration](../../tools/cli/src/backend.rs), [dependencies](../../Cargo.toml), [pinned versions](../../Cargo.lock) | Type diagnostics and execution of the resulting program |
| New primitive | [Store generation](../../tools/cli/src/resources.rs), [signatures](../../packages/core/scoped_store.gleam), [compilation](../../tools/cli/src/runtime.rs), [Erlang implementation](../../runtime/beam/aiv_rt.erl), effect analysis and context | Denial without permission, authorized use and effect propagation to the caller |
| Commands and distribution | [Aiv Kit entry point](../../tools/cli/src/main.rs), [packaging](../../runtime/beam/package.escript), [justfile](../../justfile) | [CLI tests](../../tools/cli/tests/cli.rs), [BEAM tests](../../tools/cli/tests/beam.rs) and a reproducible example from the [reference](../../README.md) |
| Product change | [Specification](specification.md), [edge cases](errors.md), [trial](lab/acceptance.py) and [observations](observability.md) | Test the new interpretation, explain what happens to earlier ones and preserve the evidence for each version |

The results in this chapter belong to the milestones they describe. When a release resolves a historical limitation, record which test started passing, what guarantee it added and the first version that provides it.

## 0.2.0-dev.4 · Check the cheaper alternative

A first-class policy check for unchanged Gleam files matched Aiv on eight workflow controls. Both benefited from a shared replay library. The [new comparison](delivery.md) also tested scoped edits, an optional grouping grammar and a separate host with actual database recovery. New projects stay on edition 1. The repository now stores the guide inputs and fingerprint. The standalone document remains the product reference and travels with published previews.

## 0.2.0-dev.5 · Teach, compose and specialize

The shared editor now accepts unchanged Gleam files. [New authors](teaching.md) received compiler-generated instructions. Three station operations composed from one revision and passed an independent behavior check. A permissive gate still passed static checks.

The original six-language application remains an adverse result for Aiv. Smaller trials identified repeated work in transfers. A limited grammar now owns the state layout, rejection path, conservation and simultaneous updates. A fixed contract can also own exact routes. The [transition crate](../../compiler/transition/Cargo.toml) is independent of the original parser. It emits ordinary pure Aiv for a BEAM application or checked C++ for a single native function. [Both targets](native.md) have explicit limits. No general runtime replacement was approved.

## 0.2.0-dev.6 · A backend with interrupted writes

The [backend trial](service.md) took the earlier durable experiment into a reusable host. A pure program can repeatedly answer requests or vote on an immutable write. A test of multilingual search caught double decoding in the pipe. A separate review found that a host could lose duplicate keys before checking the request. Both paths gained executable regressions. Stock Gleam with the same decision type remains a viable alternative.

The packager now reads compiled imports. It retains all application roots and filters compiler-owned modules and functions. The unused HTML site generator inherited from the compiler was removed along with its assets and 60 associated tests. The product guide remains the project record.

## 0.2.0-dev.7 · Derive the repeated parts of a service

The first durable trial left the application responsible for most storage and transport code. The [next iteration](infra.md) derives a local reader, relational projections, ordered import maps, versioned updates and controlled replacement of source tables. It also checks the actual initial read action before calling the adapter. A standalone notebook can run without authored Python or SQL. The larger service still needs a trusted host. Keep this experiment distinct from improvements in Aiv syntax or BEAM throughput.

## 0.2.0-dev.8 · Teach and measure a complete change

Aiv introduced its own [equation declarations](equations.md) and a single-source profile. Explicit capabilities survived type inference. Early trials favored decision rows for a small console task. [Luna at low effort](luna.md) struggled to combine rows and pattern matching in a larger worker. A restricted card and typed feedback helped complete the change. The missing versus null distinction became a runtime operation after two incorrect deliveries. No cost advantage has been established.

## 0.2.0-dev.9 · Select and verify examples

The parser gained compact field reads, typed object literals and String interpolation. We retained Boolean decision rows, exhaustive patterns and recursion. We then changed [teach](topics.md) to return selected examples or checked operation cards and replayed the same requirements at different reasoning settings. The smallest prompt confused the author. Subsequent trials preserved the unsuccessful drafts and isolated selector costs. Luna at xhigh effort completed all six paired warehouse deliveries with one repair. Luna at low effort completed one. Astra at Ultra completed all six without repair.

## 0.2.0-dev.10 · Read, edit and observe

Eight authors submitted an edit without a lesson. A ninth session did not submit. Two files passed on dev.9. After fixing lowercase Boolean spellings and multiple case subjects inside objects, all eight unchanged submissions passed. The [study](topics.md) reports prediction quality separately. We kept one equation header and made the [approval example](../../examples/approval/src/main.aivl) executable with named input types and inferred returns. The new [sigils](equations.md) keep printing, recoverable failure and trace output separate. Six later edits passed with both spellings. The sigil group used slightly more text. The next verification added direct parameter field types to operation cards, including reads in clause guards.

## 0.2.0-dev.11 · Name types once and simplify matches

Ordered domain inputs can now supply equation annotations. The scoped editor preserves the checked interface and `describe --signature` returns it in one line. Indented arms share the existing matcher. In [twelve edits](topics.md) the new spellings shortened the median visible text. Three input edits called a missing dependency. All six list edits passed. A post-hoc helper isolated the dependency failure. The original scores remain unchanged.
