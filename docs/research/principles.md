# Aiv design principles and feature admission

All three principles still guide the design. The [store and request reviews](decisions.md) apply these principles to the current preview. The quotations below are English translations of the original principles. Each proposal should identify the principle it applies, where it stops working and which test could change the decision.

## 1. Bound what the AI needs to understand

> **The total complexity of an application can grow indefinitely, but the complexity the AI needs to understand to implement an operation should remain bounded whenever its contracts allow.**

**Working rule.** If the contract and its relevant dependencies stay the same, adding unrelated features should let the AI solve the same task without expanding its context.

In the [context experiment](results.md), authorizing just one function kept the response small even as query time increased. A type error in an unrelated module prevented the query from returning a result. The volume the AI reads, the work the compiler does and the availability of the query are three separate properties.

**Limit.** A new rule on unfollowing changes who may receive a notification. An AI that only sees the publication signature might update the function and miss the change to delivery. The system must identify that dependency and supply the part of the contract that changed. A token budget never justifies hiding an obligation.

**Test.** Repeat the same task with more unrelated modules, keeping permissions and tests fixed. Then change a relevant obligation. Measure reads, total tokens per accepted delivery, latency, retries and success rates for both series. The second series must trigger a review of the affected operations. Narrowing permissions to reduce context would distort the comparison.

## 2. Derive what the contract already determines

> **Every decision the compiler can resolve correctly and deterministically should disappear from the code the AI needs to write.**

**Working rule.** Derive each consequence of the approved contract once. Keep the generated result, its origin and the way to verify it visible.

The [architecture experiment](../architecture-by-goal.md) expanded a list of operations into a manifest with the same effective permissions in the editorial example. The compact representation took 71 tokens instead of 109. A script performed the expansion. The current CLI does not yet accept the shorthand.

**Limit.** Deriving permissions from imports the AI just added would also be deterministic. Importing the store would be enough to grant itself access. Authorization must come from a protected policy. If the request allows manual or automatic publication, [a product example](specification.md) must settle the difference before generating the operation.

**Test.** Compare the explicit and derived forms. They must have the same effective permissions, produce the same results and reject the same unauthorized changes. Measure the cost of writing, editing, diagnosing and reviewing both versions. Reject any shorthand whose expansion hides an increase in authority.

## 3. Separate implementation freedom from authority

> The AI should be able to decide how to solve a problem within its domain, while the language determines which resources it may use, which boundaries it must respect and which guarantees it must satisfy.

**Working rule.** Product engineering sets the behavior and acceptable authority. The AI chooses the implementation. Aiv checks what it can prove and requires an identified owner for conditions that depend on the outside world.

Today Aiv [rejects a query that writes through a helper](status.md). The generic `Write` permission still allows a service to switch its target from a chapter to a membership. In the [conditional example](../../examples/intent/), the service can only commit the supplied request. Even with this boundary, an editor could lose permission between reading and committing. The component that owns the change must check authorization at commit time.

**Test.** Try a permitted solution, an attempt to expand authority and a revocation mid-operation. Verify responses and actual changes externally. In the [local acceptance model](scenario.md), checking responses alone caught 8 of 13 deliberate faults. Including writes, notifications, receipts, intermediate state and recipients caught all 13. This finding applies only to that in-memory model.

## Questions for admitting a feature

The [initial criterion](../architecture-by-goal.md) required a concrete error, a useful diagnostic and a simple valid alternative. These questions extend it to a system where the AI also writes the tests and maintains the product.

| Question | Evidence for the decision |
|---|---|
| Which problem does it prevent and who experiences it? | Original request, minimal example that fails today and observable consequence |
| What exactly does it prevent and what remains possible? | Invalid variant, valid variant and a counterexample defining the limit of the guarantee |
| How will the AI know what to fix? | Diagnostic with the failing path, outstanding obligation and a repair that preserves permissions |
| What can be derived and what must product engineering decide? | Two interpretations with different outcomes or a verifiable derivation from approved decisions |
| Would a library, profile or Aiv Kit suffice? | Smallest alternative tested with the same permissions, inputs and acceptance criteria |
| How much context and work does it actually save? | [Cost per accepted delivery](evaluation.md), including failed attempts, plus compilation, runtime, memory and maintenance costs |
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

**Indirect writes from a query.** Keep effect checking in the core. Inspecting the private helper's signature would be insufficient. Aiv follows the call chain and emits `E201`. A read-only query remains valid. This capability exists in 0.1.0 with the [limits of the current analysis](language.md).

**Mandatory directories for every program.** Defer a universal requirement. Moving files to `domain/` and `ops/` increased the original example from 472 to 483 tokens. The English rerun went from 461 to 472. Another variant with three roles and an opaque type still allowed writes to a membership. Try an Aiv Kit template first. Require roles in a profile only if they reduce errors or lookups under the same permissions without exposing protected constructors. That comparison remains open.

Each review must record the chosen destination, evidence, version, limits and test that would justify reconsideration in the [decision record](decisions.md). The [roadmap](roadmap.md) distinguishes available capabilities from proposed work.
