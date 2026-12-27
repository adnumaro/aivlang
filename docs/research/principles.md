# Aiv design principles and feature admission

Five principles guide the design. The [roadmap](roadmap.md) applies them to the current preview. Each proposal should identify the principle it applies, where it stops working and which test could change the decision.

## 1. Bound what the AI needs to understand

> **The total complexity of an application can grow indefinitely, but the complexity the AI needs to understand to implement an operation should remain bounded whenever its contracts allow.**

**Working rule.** If the contract and its relevant dependencies stay the same, adding unrelated features should let the AI solve the same task without expanding its context.

In the [context experiment](results.md), authorizing just one function kept the response small even as query time increased. A type error in an unrelated module prevented the query from returning a result. The volume the AI reads, the work the compiler does and the availability of the query are three separate properties.

**Limit.** A new rule on unfollowing changes who may receive a notification. An AI that only sees the publication signature might update the function and miss the change to delivery. The system must identify that dependency and supply the part of the contract that changed. A token budget never justifies hiding an obligation.

**Test.** Repeat the same task with more unrelated modules, keeping permissions and tests fixed. Then change a relevant obligation. Measure reads, total tokens per accepted delivery, latency, retries and success rates for both series. The second series must trigger a review of the affected operations. Narrowing permissions to reduce context would distort the comparison.

## 2. Derive what the contract already determines

> **Every decision the compiler can resolve correctly and deterministically should disappear from the code the AI needs to write.**

**Working rule.** Derive each consequence of the approved contract once. Make the generated result, its origin and the way to verify it [available on demand](#5-generate-information-on-demand).

The [architecture experiment](../architecture-by-goal.md) expanded a list of operations into a manifest with the same effective permissions in the editorial example. The compact representation took 71 tokens instead of 109. A script performed the expansion. The CLI derives the module graph for the [two-module service form](web.md#start-with-two-modules). It accepts no shorthand for other programs.

**Limit.** Deriving permissions from imports the AI just added would also be deterministic. Importing the store would be enough to grant itself access. Authorization must come from a protected policy. If the request allows manual or automatic publication, [a product example](specification.md) must settle the difference before generating the operation.

**Test.** Compare the explicit and derived forms. They must have the same effective permissions, produce the same results and reject the same unauthorized changes. Measure the cost of writing, editing, diagnosing and reviewing both versions. Reject any shorthand whose expansion hides an increase in authority.

## 3. Separate implementation freedom from authority

> The AI should be able to decide how to solve a problem within its domain, while the language determines which resources it may use, which boundaries it must respect and which guarantees it must satisfy.

**Working rule.** Product engineering sets the behavior and acceptable authority. The AI chooses the implementation. Aiv checks what it can prove and requires an identified owner for conditions that depend on the outside world.

Treat a [data classification](storage.md#entity-projections) as a minimum protection requirement. Never infer consent or a reader role from it. Let an agent see the obligation and test with synthetic values. Require independent approval to weaken it.

Aiv [rejects a query that writes through a helper](../../examples/rejected/src/main.aivl). [Resource-specific effects](../../tools/cli/tests/resources.rs) distinguish the target store. In the [conditional example](../../examples/intent/), the service can only commit the supplied request. In the [document service](access.md), the host rechecks authorization inside the transaction. An external directory can still change before commit.

**Test.** Try a permitted solution, an attempt to expand authority and a revocation mid-operation. Verify responses and actual changes externally. In the [local acceptance model](scenario.md), checking responses alone caught 8 of 13 deliberate faults. Including writes, notifications, receipts, intermediate state and recipients caught all 13. This finding applies only to that in-memory model.

## 4. Prefer one concise spelling

> **For the same operation with the same guarantees, minimize the number of valid spellings and the tokens required to produce a correct change.**

**Working rule.** When two spellings express the same checked operation, choose one. Teach it, generate it and enforce it on both complete files and scoped edits. Aiv has one syntax. A change of syntax rewrites every Aiv source of the tree in the same version. Prefer a shorter form that keeps inputs, order, effects and failure handling explicit. Count the cost of the rule itself. An author should never have to choose a syntax by running a tokenizer.

**Example.** A sequence of named functions has one direction of evaluation. In `x |> clean scale(2)` the compiler supplies the previous result as the first argument of `scale`. A single call stays `clean(x)`. The one exception is a row that builds an element of a page from several parts, as in `[title, tasks] |> html.section`. As a call [it would end in a run of closing brackets](evidence.md#the-closers-of-a-view). `aivk build` writes each of these forms, also from nested calls. The [paired measurements](innovation.md#call-order-and-token-cost) track source length and how many calls the author must keep open at once.

**Limit.** Fewer tokens can remove opportunities for mismatched delimiters. They can also conceal a missing check or a swapped argument. A shorter program that drops an obligation fails admission. The compiler can reject specific alternative spellings. General equivalence of arbitrary implementations lies outside this rule. The [single-deletion experiment](evidence.md#can-a-shorter-chain-hide-a-missing-step) kept the same six wrong outputs after removing eleven syntactic deletion sites.

**Test.** Submit equivalent and invalid examples to the same Kit. Require the accepted form to run and the alternatives to produce a local repair. Compare token counts with a declared tokenizer and newline policy. For fresh author trials, include instructions, tool responses, errors and retries. Track syntax failures separately from wrong behavior that compiled.

## 5. Generate information on demand

> **Any information that can be reconstructed deterministically should be generated on demand and kept out of the agent’s context until it is needed.**

**Working rule.** Show the obligations that affect the decision now. Let the agent inspect the relevant detail from the same approved inputs when it needs to explain, diagnose or verify a result. Keep secrets out of both summaries and expanded views.

**Example.** An agent changing who may edit a document needs the ownership check and the fields an editor may change. It can request the generated SQL when investigating a rejected write.

**Limit.** If the ownership check changes, surface the change before the agent acts. If the rule cannot be reconstructed, mark it unknown and identify the missing evidence. A shorter summary that hides a new obligation fails this test.

**Test.** How much less code can the agent write while preserving or strengthening the same guarantees? Compare explicit and derived code on matched tasks. For each, compare full context with details supplied on demand. Fix the permissions and independent acceptance tests in advance.

Count the source tokens the agent writes, including contracts and tests. Report input tokens (including repeated reads), repair costs and verification costs separately. Include failed attempts in the [total cost per independently accepted change](evaluation.md) and report the acceptance rate.

## Questions for admitting a feature

The [initial criterion](../architecture-by-goal.md) required a concrete error, a useful diagnostic and a simple valid alternative. These questions extend it to a system where the AI also writes the tests and maintains the product.

| Question | Evidence for the decision |
|---|---|
| Which problem does it prevent and who experiences it? | Original request, minimal example that fails today and observable consequence |
| What exactly does it prevent and what remains possible? | Invalid variant, valid variant and a counterexample defining the limit of the guarantee |
| How will the AI know what to fix? | Diagnostic with the failing path, outstanding obligation and a repair that preserves permissions |
| What can be derived and what must product engineering decide? | Two interpretations with different outcomes or a verifiable derivation from approved decisions |
| Would a library, profile or Aiv Kit suffice? | Smallest alternative tested with the same permissions, inputs and acceptance criteria |
| How many spellings, tokens and repairs does the feature remove? | Equivalent forms removed, maximum call depth, source tokens and [cost per accepted delivery](evaluation.md), including failed attempts, compilation, runtime, memory and maintenance |
| Who verifies the outcome when something fails? | Static check, runtime owner, independent signal and behavior when evidence is missing |
| How will the feature evolve or be retired? | Version change, historical compatibility, regression test and condition for revisiting the decision |

A violation of a required guarantee blocks adoption of that solution. When information is missing, record the outstanding experiment. Token savings never justify increasing authority.

## Where each solution belongs

| Destination | Criterion |
|---|---|
| Language core | A common property requires type, control flow or effect information that smaller alternatives cannot preserve |
| Aiv Kit | The improvement comes from selecting context, explaining a failure or generating an equivalent representation |
| Library, adapter or profile | The rule depends on an operation, a provider or a family of applications |
| Defer or reject | A decisive comparison is missing, an existing alternative suffices or a guarantee fails |

### Two decisions applied to the prototype

**Indirect writes from a query.** Keep effect checking in the core. Inspecting the private helper's signature would be insufficient. Aiv follows the call chain and emits `E201`. A read-only query remains valid. The [reference](reference.md#effects-and-failures) describes effect rows and grants.

**Mandatory directories for every program.** Defer a universal requirement. Moving files to `domain/` and `ops/` increased the original example from 472 to 483 tokens. The English rerun went from 461 to 472. Another variant with three roles and an opaque type still allowed writes to a membership. Try an Aiv Kit template first. Require roles in a profile only if they reduce errors or lookups under the same permissions without exposing protected constructors. That comparison remains open.

Record the decision, version, evidence, limits and test that would justify reconsideration in the [changelog](../../CHANGELOG.md) and the affected chapter. The [roadmap](roadmap.md) distinguishes available capabilities from proposed work.
