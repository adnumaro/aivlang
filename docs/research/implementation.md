# Implementation · What to build first and what to leave outside the language

The [implemented tools](teaching.md) scope and compose edits. The [independent compiler](native.md) handles integer transfers. A future [0.2](roadmap.md) environment with protected evaluation would let an agent ask the compiler **what it needs to produce a specific outcome at a particular point**. Today the agent can discover which functions are available in a module. The next step is to determine which ones help in this branch, which contracts would prevent their use and which test could disprove the solution. This section proposes a future interface. The commands shown here are unavailable today.

## 1. From a list of symbols to a programming question

Suppose a publishing service already checks permissions but still needs a success branch. The tool already knows the expected type, inputs, scope and available capabilities. Its response might look like this.

```text
$ aivk context chapters/publish --at 24:7 --goal Published --budget 240
expected   Published<request>
requires   Receipt<request, chapter, revision> and a pending event
available  proposed, chapter, revision, request
producer   publication_store.confirm(proposed, revision, request)
branches   Confirmed(r) | Conflict | Unknown(request)
excluded   store.put  provides no evidence of the version or event
test       lose the response after commit, repeat the request with the same key
```

The 240-token limit illustrates the interface. Its feasibility remains unproven. The agent can request the types, a test, an adapter specification or a producer’s effects. **Sometimes the useful answer is “no authorized path exists.”** In that case the tool would show the obligation that lacks a producer and where the contract needs review. Expanding permissions should never be its first suggested repair.

### Algorithm for a first version

1. At the edit point, retrieve the expected type and the values still live. Track outstanding dynamic preconditions separately from those already checked and those invalidated since the last suspension.
2. Start from the desired outcome and search backward through an index of functions that produce that outcome or the evidence it requires. Use types to resolve names. Textual similarity is insufficient.
3. Filter candidates using the effective policy, remaining effects and resources still available in the forward analysis. An expired borrow stays invalid even if using it would be cheap.
4. If there is a single required mechanism and a tested template, generate the skeleton and leave the policy decisions open. If several alternatives have different semantics, explain the difference. If the budget runs out, mark the query result as partial and leave feasibility unresolved.
5. Always preserve the required contract, relevant prohibitions and outstanding branches. Rank additional context by usefulness and size. Warn if the essentials do not fit. Return stable symbol identifiers and the premises used so that later edits can request only changes.
6. Check the actual patch against the policy revision and its dependencies. The assistant’s response alone can never certify the program.

[ChatLSP and Hazel](https://arxiv.org/abs/2409.00921) provide a precedent for selecting semantic context from incomplete programs. [Aider](https://aider.chat/docs/repomap.html) prioritizes parts of a repository map within a token budget. [PICARD](https://arxiv.org/abs/2109.05093) constrains decoding through incremental parsing in another domain. For Aiv, I would begin with a CLI query compatible with any provider. Requiring control over model sampling would limit adoption. What Aiv would need to demonstrate is the benefit of filtering and completing code using the pending effect, owner and protocol branches alongside the type.

## 2. Integration with the current compiler

| Project component | First experimental change | Acceptance criterion |
|---|---|---|
| [syntax.rs](../../tools/cli/src/syntax.rs) | Preserve the declaration kind and contract positions | Both shorthand and explicit signatures produce diagnostics at the original source locations |
| [project.rs](../../tools/cli/src/project.rs) | Compute the effective policy and compare it with the approved reference | Removing `calls` or moving a module cannot silently expand permissions |
| [backend.rs](../../tools/cli/src/backend.rs) | Distinguish partial results from complete analysis and retain independent signatures | A valid function remains queryable when an unrelated module fails. The final build remains blocked |
| [effects.rs](../../tools/cli/src/effects.rs) | Add nominal resource identity and a summary per outcome in the supported subset | An alias cannot hide a write or attribute another operation’s receipt to the current operation |
| [context.rs](../../tools/cli/src/context.rs) | Index producers by signature and explain inclusions, exclusions and missing data | The CLI reports incomplete results. Stale results cannot authorize changes |
| [runtime.rs](../../tools/cli/src/runtime.rs) and [primitives](../../runtime/beam/aiv_rt.erl) | Introduce one adapter with a specific atomic operation and a test double that injects faults | Two writers targeting the same revision cannot obtain two different confirmations. Losing a response cannot duplicate the change |

The incremental designs of [rustc](https://rustc-dev-guide.rust-lang.org/queries/incremental-compilation-in-detail.html) and [Salsa](https://salsa-rs.github.io/salsa/overview.html) suggest recording dependencies between queries. Changing a private function may invalidate its effect summary and its callers. If the checked interface remains unchanged, some external computations can be reused. A policy change, adapter version, schema revision or new compiler version is also an input. An unchanged file path cannot guarantee that a result is still current.

I would first test a cache of verified summaries for interactive work alongside a full control build. I would defer a permanent Gleam fork until we establish which information its current interfaces actually lack. Plausible reasons for a fork include effects in higher-order functions, preserving captures through generics and partial analysis inside a malformed function body.

## 3. Selecting mechanisms for performance

A plan for a device or database must distinguish mandatory guarantees from costs that can be optimized. Discard any plan that violates a mandatory condition before benchmarking it. For compatible plans, each target needs its own latency and memory distributions.

| Case | Candidate plan | Measure before adoption | Disqualifying condition |
|---|---|---|---|
| Frequently used pure rule | Local code, immutable data, no process boundaries | Time per operation, allocations and code size | Generated code hides external calls |
| Independent requests | Supervised processes with per-resource admission limits | Queued work, wait time, cancellations and p99 | A mailbox can grow without bound or the owner can block |
| Motion samples | Keep only the latest per source when the contract allows it | Age of the consumed sample, loss and memory | Events that change interaction state are lost |
| Durable changes | Dedicated local commit, potentially batched | Commit p50, p95 and p99, retries and log size | Responding before the agreed durability level or reordering a dependency |
| Audio, XR or GPU computation | Native kernel, borrowed buffer and control in Aiv | Missed deadlines, queues, copies, synchronization and retention | Blocking call or unverified lifetime on the critical path |
| Batch numerical work | Vectorization or a specialized library | Time to a usable result and accuracy, including transfer | Changes in precision or operation order that violate tolerance |

BEAM application code is a good starting point for studying coordination. [Long-running native functions](https://www.erlang.org/doc/apps/erts/erl_nif.html) can interfere with schedulers. For devices I would explore a separate native process when isolation is needed, or a very short native call with controlled resources when measured copying costs justify the risk. A native code failure inside the virtual machine may affect the entire VM. Reference handling in [WIT](https://component-model.bytecodealliance.org/design/wit.html) provides a useful vocabulary for ownership and borrowing while leaving the first backend choice open.

The [local messaging results](results.md) show how optimizing the interface type without measuring the preceding conversion can mislead. The flow must reveal who allocates, who copies and who may retain data. Before promising predictable timing, I would measure the application under load and at saturation. [Erlang profiling](https://www.erlang.org/doc/system/profiling.html) provides tools for investigating specific costs. The demand protocols in [Reactive Streams](https://www.reactive-streams.org/) illustrate how to bound work on asynchronous links. A bound on each link cannot establish a global bound if the number of links is unlimited.

### Expected cost of each guarantee

- Nominal identifiers and static prohibitions may be erased when the underlying representation is identical and never crosses an unchecked boundary. Verify this in the generated code. The name of an abstraction alone cannot justify a zero-cost claim.
- Revocable permissions require a lookup or validation at the point of use. A static permission must never extend an expired session.
- Checking a revision requires shared state with appropriate semantics. A per-process table cannot provide that coordination.
- A persistent receipt adds writes, retention and a lookup policy. If the scope lasts only as long as a process, a receipt with that scope may suffice. Document its limited lifetime accurately.
- A generic abstraction with many parameters can increase compilation time, code size or diagnostic complexity. Measure how many combinations are actually used before specializing paths.

## 4. What to return to the agent when no solution exists

```text
Location    chapters/publish · Conflict branch
Promise     success with a receipt for chapter 42, revision 7, request X
Available   version conflict · no receipt
Origin      confirm → Conflict → return Published
Allowed     return Conflict or reconsider the decision under an explicit policy
Test        another editor commits the revision before this request
```

The suggested repair preserves existing authority. A suggestion to remove the precondition might let the application compile at the cost of the guarantee. The agent should have no access to delete the external criteria used to evaluate its solution.

## 5. What I would test in the next iteration

**Experiment A.** Run the same publication operation with a Gleam library and the Aiv checker. Try to make each accept a receipt from another request. Also test a legitimate retry and a lost response. Observe every response and the final state. The SQLite reference is already available for comparing local semantics.

**Experiment B.** Apply the same analysis to a window with several simultaneous queries. If the compiler needs to know terms such as “chapter” or “window”, the abstraction is too specific. The core checker should concern itself only with identity, validity, protocol and return values.

**Experiment C.** Give agents the same tasks with and without filtering by obligation, keeping access and tests identical. Include a task where the correct answer requires expanding context to detect a change in another module’s contract. The [empirical protocol](evaluation.md) explains how to distinguish the benefit of a tool from that of new syntax.

For now, I would defer investment in an operating system written in Aiv, a graphics engine, a universal scheduler, a new package manager or a set of architecture-specific keywords. Each needs its own evidence of necessity.
