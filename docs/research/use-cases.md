# Use cases that guide design decisions

The first case requires preserving an operation. The second requires discarding a result that was once valid. Both have executable experiments. Cases 03 through 05 are research scenarios. They describe future acceptance tests and confer no runtime guarantees.

## 01 · Publishing a chapter

**Request.** “Publish the current revision of a chapter only once when two different people have approved it. Notify its followers.”

The [worked specification](specification.md) defines a supported subset. The [guarded service](access.md) publishes a stored revision after the configured quorum. The [dispatcher](dispatch.md) materializes a local marker. For [in-app delivery](followers.md), count a durable notice retrievable by the eligible follower. A person's attention and delivery by email are outside this contract. The original [interactive case](scenario.md) covers twelve situations in a model. A local marker cannot establish receipt by followers.

## 02 · Search on a mobile screen

**Request.** “As I type, show me only the results of my latest search on this account.”

A search for “sun” finishes after a search for “sunday”. The user has also closed and reopened the screen. The AI can discard the old response at the point of application if the contract identifies the session, screen, generation and query. Comparing only the text fails if the user types “sun” again. The product engineer must decide whether to show cached results offline and how old they may be.

The [view example](../../examples/protocol/view/src/main.aivl) checks generation and request identity without rendering a UI. The [protocol checker](protocol.md) rejects reuse after reopening. The caller still supplies the current generation. The [interleaving trial](interaction.md) explains why checking too early fails. The future acceptance test must observe zero stale applications and count discarded responses without logging the query.

## 03 · Offline collaborative editing

**Request.** “Let two people work offline and keep both of their contributions when they reconnect.”

The AI can merge changes to independent fields if the contract allows it. If both people renamed the same chapter, the rule must be explicit. Keeping both proposals, selecting one and surfacing a conflict lead to different product behavior. A test reverses the order and repeats deliveries. It checks that replicas converge, the conflict policy holds and no content silently disappears. The [data research](data.md) distinguishes convergence from validity.

## 04 · Audio and extended reality

**Request.** “Keep playback smooth even when several position updates arrive late.”

The product engineer specifies what may be skipped and what must stay synchronized. The AI bounds the work per cycle, checks borrows and chooses an allowed form of degradation. When the provider can guarantee bounded work, the audio loop excludes operations with unbounded cost. Observability data is collected outside the loop. Acceptance requires measuring tail latency, dropouts and unreleased resources on the target device. BEAM alone cannot certify a physical deadline. See [audio and XR](interaction.md) and [resource management](systems.md).

## 05 · Computation and robotics

**Request.** “Show a trajectory only when the calculation is reliable and the samples belong to the current step.”

The product engineer defines tolerance, units and the response to stale data. The AI may display a trajectory only when those conditions hold. Reaching the iteration limit does not establish convergence. The test introduces an incorrect unit, a sample from the previous step and a calculation that finishes outside tolerance. It checks why each result was discarded and how the error evolves. The [scientific study](science.md) documents the boundary between type validity and physical truth.

## What the AI should be able to reuse

| Element | Publication | Screen | Computation |
|---|---|---|---|
| What identifies the work | Request and revision | Session, instance and query | Step, sample and configuration |
| What invalidates it | Changed revision or permission | New query or new instance | Stale sample or unmet tolerance |
| What attests to the outcome | Receipt and notification work | Application to the current view | Calculation validity report |
| How to proceed after failure | Recover with the same identity | Discard if no longer relevant | Recompute or report uncertainty according to policy |

The first autonomous demonstration must complete cases 01 and 02 without adding product-specific keywords. The remaining cases test the design and its future limits. They leave the initial release free of any commitment to build a graphics or robotics platform.
