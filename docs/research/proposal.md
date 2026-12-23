# A proposal for Aiv · The outcome contract

**The first question Aiv should be able to answer is “What entitles me to say this operation ended this way?”** Current permissions tell us which calls may occur. They would allow a function to report success before committing. This proposal connects what is allowed, what must already have happened and what remains pending when each result is returned.

This is a design hypothesis. All the code in this chapter illustrates semantics that remained to be implemented, in a syntax that Aiv no longer has. The [lab examples](results.md) define the scope of the first tests. [Prior work](prior-art.md) establishes that typestate, effects, contracts and trace analysis are all existing ideas in their own right.

## 1. Start with the failure and choose the smallest tool

| Failure to prevent | First mechanism I would test | When we would need to extend the language |
|---|---|---|
| Confusing a chapter with a membership | Nominal types, resource keys and opaque modules | The type is lost at the adapter boundary or a generic permission allows access to another resource |
| Bypassing a business operation | Closed API, external call policy and visibility review | A returned function or closure carries an undeclared capability |
| Claiming success without confirmation | A result whose success variant requires a private receipt issued by the adapter | A receipt from a previous request of the same type can be reused |
| Using a resource after returning it | Controlled scope, automatic return and borrowing | The resource escapes in a message, container, closure or asynchronous task |
| Applying results to a new view | An adapter checks generation and revision when applying the result | The relationship must be preserved across modules and cancellation paths |
| Choosing the wrong algorithm | Property tests, examples and domain review | Only if the property has a checkable specification worth writing |
| Missing a physical deadline | Measurements on the target hardware, a degradation policy and admission limits | Prohibited operations on a critical path can be detected statically |

[Gleam opaque types](https://tour.gleam.run/advanced-features/opaque-types/) suffice for the first trial of a private receipt. That gives us a reason to start without a fork. A decisive test is to try swapping two valid receipts of the same kind obtained from different requests. If a library and a local comparison solve the problem at the same cost to the caller, extending the type system would be premature.

## 2. An example that eliminates repetitive decisions

We could write the following contract once in an approved part of the project. The context determines the owner and the file name identifies the operation. Explicit parameters show which data must never be guessed.

```text
operation Publish(chapter: ChapterId, expected: Revision, key: RequestId)
  requires PublishChapter(chapter)
  decide publication.allowed
  commit Chapter(chapter) at expected
    Reviewed -> Published
    stage ChapterPublished
  returns Published | Denied | Conflict | Pending
```

The adapter receives the requester and project scope from an authenticated environment. Membership is checked again at commit or protected by an equivalent condition. The word `stage` promises only that the event becomes pending alongside the change. The request identifier is bound to the original identity, target and inputs.

The agent implementing the editorial policy needs only the pure function for its task. It receives no connection, arbitrary storage key or access to credentials.

```aiv
allowed chapter policy = distinct_count(chapter.approvers) >= policy.minimum
```

This [executable rule](../../examples/approval/src/main.aivl) is available in edition 3. The [domain](../../examples/approval/src/domain.aivl) declares `approvers: List(ApproverId)` and `minimum: Int`. The [manifest](../../examples/approval/aiv.toml) supplies the nominal types by name and position. The compiler infers a Boolean result and an empty effect row. A record with identical fields under a different type name fails. Run `./bin/aivk describe main.allowed examples/approval --json`. The surrounding publication protocol remains a proposal.

This decision could be wrong if it counts approvals from another revision. A general checker cannot infer the rule. In this domain I would make `approvers` represent only valid approvals for the candidate revision and add a test for a change of revision. If the contract already includes the `Reviewed -> Published` transition, the state check is generated once.

### What each result would have to prove

| Result | Required evidence | What the interface could say |
|---|---|---|
| `Published` | Receipt for this specific operation, committed version and a reference to the pending event | “Revision 7 was published” |
| `Denied` | This attempt was denied without committing a new change | “You don’t have permission to do this” |
| `Conflict` | The commit precondition failed | “The chapter has changed. Refresh the view” |
| `Pending` | The response may have been lost and a stable identity is available for lookup or retry | “We’re checking whether the chapter was published” |

A denial now cannot establish whether an earlier attempt completed. Confidentiality may require concealing even the existence of the resource. The adapter must specify which information may legitimately be returned in each case.

**The smallest initial implementation** would make the trusted service the only component that can turn the rule’s result into one of these outcomes. In a second stage, if composite operations become necessary, the compiler would explicitly check the provenance of receipts and the live resources in each branch.

## 3. One idea across very different products

The reusable relationship connects **a specific observation, the scope of its validity and the action it still permits**. What was observed may change before the action occurs. The resource owner makes the final decision.

| Product | Required observation and identity | What invalidates it | Who checks at the point of use |
|---|---|---|---|
| Editor | Document, instance, revision and query | Closing, reopening, editing or a later search | UI queue |
| Mobile application | Session, screen and request | Account switch, destruction or cancellation | Presentation state owner |
| Ledger | Order and canonical transfer data | Reusing the key with different data | Ledger adapter |
| Multiplayer game | Move and game turn | Turn advances or action repeats | Authoritative simulation |
| Augmented reality | Image, reference space and capture time | Tracking or spatial epoch changes, or buffer return | Native environment |
| Operating system | Service reference and generation | Restart or revocation | Kernel or responsible service |
| AI tool | File, contract, policy and dependencies read | Concurrent edit or authorization change | Patch application tool and compiler |

The specific mechanisms are documented in [systems](systems.md), [interaction](interaction.md), [science](science.md) and [data](data.md). Only some need a version comparison. A stream of samples may tolerate losses. A ledger must preserve identity. The contract determines when a check makes sense.

The proposal most specific to Aiv is to extend the same discipline **to the agent modifying the program**. An edit might have been prepared against yesterday’s interface. If an unrelated function body changes, revalidating the affected part may be enough. If a recipient, the policy or an outcome obligation changes, the compiler must invalidate the proposal and show only the difference that makes it incorrect. Aiv Kit could implement this first without changing the runtime.

## 4. What the compiler would contain

### One shared description, several queries

I would keep a typed representation per operation with resolved symbol identifiers, a control-flow graph, calls and edges between resources. It would include the shape of the results, the source of authorization and the execution class. The goal is to derive the explanation for the agent from the same rules that accept the program. A second handwritten description would eventually diverge.

```text
Type           Publish(chapter, version, request) -> PublishResult
Authority      invoke PublishChapter(chapter), scoped to current project
Effects        decide {}, adapter {Read<Chapter>, Write<Chapter>, Stage<ChapterPublished>}
Success        receipt(current_request, chapter, version -> next) + staged(event)
Uncertainty    Pending(current_request)
Provider       conditional_commit + atomic_stage + lookup_by_request
```

The compiler would expand this information for inspection without requiring the developer to write it twice. A compact signature becomes dangerous when the plan behind it cannot be reviewed.

### Five steps to verification

1. **Resolve.** Identify resources, visibility, aliases and outcomes from the typed tree. Retain the role that declared the operation throughout analysis. The [current code](../../tools/cli/src/syntax.rs) preserves effect sets but loses some distinctions between the original keywords.
2. **Bound what is allowed.** Extend the [current call analysis](../../tools/cli/src/effects.rs) to nominal resources and per-operation invocation permissions. A layer may invoke `Publish` without holding `Write<Chapter>`. A string never implicitly becomes a key that grants authority.
3. **Check outcomes.** Separate each variant of an adapter result and check that all are covered. For each resource with a finite protocol, traverse pairs of program points and states. At a branch join, retain the possible states. Allow an operation only if it is valid for every state reachable in that branch. Check what evidence accompanies the result and whether any borrow remains that must stay within its scope.
4. **Choose among compatible implementations.** Compare an explicit list of requirements with authorized adapters. Reject the contract if none can satisfy it. If two plans differ in visible guarantees, require a decision from the person responsible. Measured cost can guide selection among observationally equivalent plans. [MLIR dialect conversion](https://mlir.llvm.org/docs/DialectConversion/) offers a precedent for distinguishing legal operations from incomplete conversions.
5. **Emit code and evidence.** Generate only the necessary runtime checks and a separate report of outstanding assumptions. A plan must leave the adapter disabled if any mandatory guarantee remains unmet. Keep dynamic permission, revision and epoch checks whenever the external world can change.

### Keeping the analysis tractable

For independent resources I would use separate summaries per function and resource. For relationships between two resources, such as a change and event in the same transaction, I would require an indivisible operation certified by the provider. Indiscriminately taking the product of the automata for every actor and message in an application quickly becomes impractical. Unverifiable aliases or calls in a restricted area require an explicit boundary. When the analysis exhausts its budget, it must report an unknown result. It must never silently pass.

A borrow that may be dropped differs from a resource that must be returned. The first restricts the number of uses. The second requires an exit that releases or transfers responsibility. A process may die before running cleanup. In that case an external owner must be able to recover the resource, or the contract must allow its loss. Supervision alone cannot recover external effects.

## 5. What I would delegate to each layer

| Layer | Proposed responsibility | Outside its remit |
|---|---|---|
| Aiv core | Nominal types, opacity, effects, variants, proofs that values cannot escape and control-flow checks where justified | SQL, HTTP, actors, business folders or a specific GPU |
| Application profiles | Fixed roles, declarative goals, persistence conventions, message channels and budgets | Increasing the authority the project grants |
| Adapters | Devices, data versions, atomic operations, identity, cancellation and observable deadlines | Proving their own guarantees simply by setting a configuration flag |
| Aiv Kit | Generating templates, context, permission differences, plans, tests and traces | Treating an editable fragment or stale cache as authorization |
| Integration and owner | Approving policies, adapters, product boundaries, adversarial tests and contract changes | Inferring that a well-typed program fulfills the business intent |

An application may have critical audio paths and ordinary configuration paths. I would allow a specific operation to require “no blocking, no allocation in the loop and bounded capacity” only if the backend can verify those conditions. I would preserve those conditions even if the build fails.

## 6. A minimal interface for a reviewable decision

An ordinary function should suffice when an operation only requires computation. A business profile could reserve `domain/` for passive data, `rules/` for pure decisions and `ops/` for access contracts. An audio project could organize code around resources and stages. In both cases paths restrict the role. Moving a file between folders grants no permissions.

An agent’s authority would come from the intersection of approved operations, its task and the resources it receives. Expansions of authority would be compared with a protected reference policy and reviewed separately. If the AI can change the requirement, program and tests together, verification loses its independence. The compiler alone cannot isolate an external process.

The [Aiv organization experiment](../architecture-by-goal.md) already showed that physically separating data and evidence can add text. The question for the next increment is whether we can preserve semantic boundaries with fewer repeated decisions. The relevant measure will be the cost of reaching a correct solution and maintaining it when the contract changes.

## 7. How the same product could grow without prescribing an architecture

Imagine releasing a story editor. The author wants to publish a revision. Later we add simultaneous editing, a public catalog and third-party distribution. How much of the first version would we have to throw away? I would keep the editorial rule stable, change each operation’s commitments and ask the compiler to show the cost of meeting them.

| Change approved by the team | Minimum the plan must provide | Complexity that can wait |
|---|---|---|
| An author wants to save the current chapter | Local commit with the agreed durability and visible errors | Full change history, queues, actors per chapter |
| Two editors can publish the same revision | Commit conditional on the current revision and the editor’s authority | A distributed lock service if a single store already guarantees the condition |
| The author retries after losing the connection | Preserved request identity, response recovery and an expiration policy | A generic workflow engine |
| The author must see the change and the catalog can lag | One read bound to the receipt and another with the declared tolerance | A second database if the current view already meets both needs |
| The distributor must be notified even after a crash | A recoverable record of pending work alongside the change and handling of repeated deliveries | Retaining all events as the source of state |
| The book as published on a specific date must be reconstructed | Complete versions or sufficient history, verifiable order and compatible readers | Choosing an event log if snapshots of each publication suffice |
| Two companies must approve withdrawal and one may be offline | Persistent responsibility for each step, partial outcomes and disagreement resolution | Generating compensating actions without knowledge of the business contract |

Each row changes an obligation. One implementation can satisfy several. This illustrates why declaring “use CQRS” offers little help to the compiler. Knowing that the author must read at least their own revision lets the compiler rule out a replica with no progress measurement while retaining other options.

### An output the AI could use

Suppose the only authorized provider offers conditional writes and an external queue. The team adds a requirement to notify even after a crash. The following diagnostic is fictional.

```text
Publish → Published
  missing   recoverable notification after commit
  witness   commit revision 7 → crash → no pending work
  resource  Chapter(42)
  option    store the notification with the change if the store supports it
  review    request a compatible provider otherwise
```

The short sequence explains the problem better than telling an agent to “apply the outbox pattern.” The compiler can construct it from a small library of failure transitions for known operations. It can only claim the path exists under the declared model. The adapter needs independent tests. If the failure catalog omits a crash between writing and sending, the diagnostic will miss it too.

The same idea works for a mobile screen. The witness would be “check view A → enqueue → close A → open B → apply to B”. Repair requires moving the check to the point of use with the appropriate identity and generation. No durable event is needed. The [interleaving trial](interaction.md) lets us verify the difference.

**What deserves to be specific to Aiv.** Keep the relationship between the intended outcome, the authority that legitimizes it and the conditions that invalidate it in the compiler. In the editor, that relationship selects the few signatures the AI needs. At compile time, it checks paths. When something fails, it produces a trace and suggests a test case. During integration, the same obligation lets us compare which guarantees would change when replacing a provider. The savings depend on maintaining a single description of that relationship and on the continued trustworthiness of the adapters.
