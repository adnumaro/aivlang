# Data and coordination · When is an operation complete?

When can a client take something for granted? Sending a request, storing it, changing external state, and making that change visible to someone else are four different claims. An architecture cannot eliminate the intervals between them. Aiv could give each claim a distinct type to prevent code from confusing them.

## Choose a guarantee for each operation

| Project | Design decision | Remaining cost | Lesson for Aiv |
|---|---|---|---|
| [SQLite](https://www.sqlite.org/isolation.html) | A WAL read retains a snapshot that may be stale by the next update | Write contention and possible transaction restarts | Retain the version of a value read. Reading alone gives no right to commit |
| [TigerBeetle](https://docs.tigerbeetle.com/coding/reliable-transaction-submission/) | The application persists the transfer ID before sending and reuses it if the reply is lost | Defining request equality and preserving identity across restarts | Separate business identity from attempt identity |
| [Temporal](https://docs.temporal.io/workflow-definition) | History supports replay of reproducible decisions. Activities isolate external actions | History compatibility and potential repetition of external work | Which program versions can replay a history is itself a contract |
| [Apache Flink](https://nightlies.apache.org/flink/flink-docs-stable/docs/learn-flink/fault_tolerance/) | Coordinated snapshots of operators and input positions allow computation to resume | Sources and sinks determine end-to-end guarantees | Verify the entire chain before promising a single outcome |
| [Materialize](https://materialize.com/docs/fundamentals/concepts/views/) | Incremental view maintenance with a choice of persistence or in-memory indexes | Memory, storage, and work per update | How to serve a query is a physical design choice constrained by its contract |
| [Automerge](https://automerge.org/docs/reference/documents/conflicts/) | Merges concurrent edits and retains alternatives when two authors set the same property to different values | Deciding what conflicts mean to the user | Evaluate replica convergence and decision validity separately |
| [Figma's published multiplayer design](https://www.figma.com/blog/how-figmas-multiplayer-technology-works/) | Server ordering per property, optimistic local updates, and explicit tree cycle checks | Reconciling provisional local state and relying on server authority | One product may need several merge rules at once |
| [FoundationDB](https://apple.github.io/foundationdb/testing.html) | The same asynchronous environment supports reproducible cluster simulation | Modeling failures and checking physical behavior separately | Time, randomness, I/O, and scheduling interfaces also serve as test points |

## One chapter, several kinds of consistency

Two authors edit a story offline. One adds a sentence and the other rearranges scenes. We want both to keep working. If each moves one scene inside the other, merging the links can create a cycle. If both use up the same publication quota, combining locally valid results may exceed the limit. A single database-wide strategy would serve at least one of these goals poorly.

| Intent | Proposed local rule | External checks |
|---|---|---|
| Add tags without removing any | Set union with stable identifiers | Growth and edit permissions. Future deletion needs different semantics |
| Edit text offline | Merge operations through a library that defines positions and conflicts | Version compatibility, human interpretation, and deletion handling |
| Move a scene in a tree | Validate the new relationship at the tree authority or use a proven concurrent tree algorithm | Ensure two moves together cannot introduce cycles |
| Publish revision 7 | Commit only if the author is authorized, the chapter reviewed, and the version current | Keep the permission check consistent with the change under revocation |
| Reserve the last slot | Serialize at the owner or distribute reservation rights in advance | Prevent duplicate issuance and recover rights after failure |
| Indicate who is typing | Replace and expire old observations | Momentary loss is acceptable. Keeping all presence history would raise cost and privacy concerns |

The [CALM theorem](https://arxiv.org/abs/1901.01930) links coordination-free consistency to logical monotonicity under its model. [Invariant confluence](https://arxiv.org/abs/1402.2237) asks whether merging reachable, valid states preserves the property of interest. Both help reason about the problem. Neither provides a universal procedure for deciding consistency in an arbitrary program.

### A counterexample worth showing the AI

Capacity is one. Two replicas start with an empty set. Each admits a different reservation, satisfying the local limit. Their union has two entries. A convergent set ensures replicas agree while leaving the system one slot over capacity.

I would test this idea in Aiv's compiler. For a small set of known invariants and operations, search for two valid executions whose merged results violate a rule. On finding a counterexample, present the exact values and reject the plan. Otherwise report “no counterexample within this bound.” Only a proven rule for that operation could justify omitting coordination without further authorization.

## Where each guarantee ends

**Lost reply.** If the server committed and the client resubmits with a new identity, the server may legitimately accept both commands. Request identity must survive the failure that triggered the retry and bind the requester, operation type, and relevant inputs. Reusing an identifier with changed data should never retrieve an unrelated receipt. This information needs an explicit retention period. See [TigerBeetle](https://docs.tigerbeetle.com/coding/reliable-transaction-submission/).

**Local change and notification.** A [transactional outbox](https://microservices.io/patterns/data/transactional-outbox.html) stores a change and pending event in the same local transaction. The publisher could resend an event after a crash between sending and marking it complete. A local receipt could certify `EventPending`. Certifying `EmailDelivered` would require provider evidence and a precise definition of delivery. Sharing a Boolean field makes the two claims easy for an AI to confuse.

**Changes across owners.** A [saga](https://microservices.io/patterns/data/saga.html) coordinates local transactions. Compensations are new operations with their own failure modes. Other participants can observe intermediate states. Retracting an issue that someone already downloaded cannot undo that download. Product must decide what recovery means. Aiv could require code to cover the decision or explicitly transfer responsibility to a person.

**Replay.** Even a function free of I/O can return a different result after a software update. Temporal distinguishes historical command compatibility from current evaluation. Before retiring a decoder version or changing the order of visible operations, I would require replay tests with older histories. See [Temporal's constraints](https://docs.temporal.io/workflow-definition).

**Queries.** A stale view may serve a search engine well. An author who just clicked Publish may need to see their own change. I would return a position with the receipt and allow `read at_least receipt.position` on views that can demonstrate progress against the same source. Positions in different partitions need not be comparable. At timeout the operation should explicitly report view lag or use an authorized fallback. CQRS allows separate responsibilities even on a single database. See the [CQRS guide](https://learn.microsoft.com/es-es/azure/architecture/patterns/cqrs).

## What to adopt and what to leave optional

I would adopt [FoundationDB's](https://apple.github.io/foundationdb/testing.html) ability to substitute the execution environment for failure testing. Tests should be able to replace a clock, queue, request completion, or borrow duration without rewriting domain logic. Preserve delivery order, seed, and observable results. A simulator cannot measure real memory pressure, pauses, physical storage loss, or GPU driver behavior.

I would keep full event histories optional. Some systems need data to disappear. Others need only the latest value. Storing states, rebuilding histories, and materializing reads each have different costs and risks. [Event sourcing](https://learn.microsoft.com/en-us/azure/architecture/patterns/event-sourcing) introduces migration, concurrency, and evolution requirements that many commands can do without.

**Minimal experiment.** The [commit lab](lab/confirmation.py) reproduces a lost reply and two competing writers with SQLite. It checks the local transaction boundary and records a pending event. It connects no external agent and leaves event consumption unimplemented. The [measurement report](results.md) explains what the experiment covered and what remains untested.
