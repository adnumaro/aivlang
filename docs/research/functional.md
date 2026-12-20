# How architectural patterns work in a functional language

Two editors publish revision 7 of chapter 42. Both have read that it is approved. Where do we prevent a second publication? An opaque type can restrict who constructs a revision. A pure function can reject a second attempt when given updated state. Something must also prevent two writers who saw the same old state from both committing the change. Each problem has a different owner.

**For Aiv, I would start with a pure decision and a resource-specific commit operation.** I would add a separate read view, a replayable history, or a saga when the product requires each guarantee. The following ten cases explore how much of that design belongs in the language. They include teaching examples, libraries, and code from a deployable system. The Aiv proposals are design hypotheses.

## How object-oriented are these patterns?

The premise has historical support. [Alistair Cockburn](https://alistair.cockburn.us/hexagonal-architecture/) classified ports and adapters as a structural object pattern. [Greg Young](https://cqrs.wordpress.com/documents/cqrs-introduction/) introduced CQRS by separating query and change responsibilities into two objects. Both texts describe commitments that survive a change of paradigm. An application must be able to run with another device or store. Reads and writes may need to evolve independently.

[Eric Evans's DDD reference](https://www.domainlanguage.com/wp-content/uploads/2016/05/DDD_Reference_2015-03.pdf#page=23) includes entities with identity, immutable value objects, effect-free operations, and services for transformations that fit poorly inside an entity. An aggregate bounds the invariants that must hold together. Its root can be exposed through operations in a module that controls access to state. The team must still decide whether “published” means the same thing in editing and distribution. Different vocabulary may justify two bounded contexts even if they share an identifier.

| Design question | Possible functional representation | Open decision |
|---|---|---|
| Which changes must remain consistent in DDD? | A module encapsulating aggregate state and transitions | Which data share a commit boundary |
| What does each CQRS client need to read? | Query functions over dedicated views | How much lag each reader tolerates |
| What should event sourcing retain? | An ordered event stream and a reconstruction function | Which facts suffice to recover state and how they evolve |
| What does a hexagonal port expose? | A function, message, or closed set of operations | What every adapter must guarantee |
| How can a saga recover from partial success? | Persistent state, correlation, and subsequent commands | Which steps can be compensated and how |

These decisions are independent. Young allows [shared storage](https://cqrs.wordpress.com/documents/cqrs-introduction/) when splitting responsibilities. [Using events as the source of state](https://cqrs.wordpress.com/documents/events-as-storage-mechanism/) requires being able to reconstruct it. A chapter row accompanied by a pending notification can remain the source of truth. [García-Molina and Salem's original saga](https://www.cs.cornell.edu/andru/cs711/2002fa/reading/sagas.pdf#page=1) arose from studying long transactions that allow other operations to interleave.

## From domain to adapters

### 1. F# and Scott Wlaschin's orders

In [OrderTaking](https://github.com/swlaschin/DomainModelingMadeFunctional/blob/master/src/OrderTaking/PlaceOrder.Implementation.fs#L26-L77) validation consumes an unvalidated order and produces an asynchronous result. Pricing requires a validated order. Reversing the phases yields incompatible types. [Workflow composition](https://github.com/swlaschin/DomainModelingMadeFunctional/blob/master/src/OrderTaking/PlaceOrder.Implementation.fs#L413-L435) takes functions to check addresses, obtain prices, and send an acknowledgment. These parameters act as ports. An F# function signature returning a price leaves open the possibility of contacting a service.

The [private `OrderId` constructor](https://github.com/swlaschin/DomainModelingMadeFunctional/blob/master/src/OrderTaking/Common.SimpleTypes.fs#L180-L188) channels creation through validation. [Gleam restricts opaque constructors to the defining module](https://tour.gleam.run/advanced-features/opaque-types/). Forbidding all functions in that module would prevent exposing a validated constructor. I would allow pure functions alongside the type. Types per phase require maintaining conversions and errors, so I would reserve them for sequences where reversing the order causes a real failure.

### 2. Clojure and object patterns

[Peter Norvig](https://www.norvig.com/design-patterns/design-patterns.pdf#page=16) shows how selecting a function implements *Strategy*. In first-order Aiv, I would use one variant per editorial policy and a decision function with `case`. For *Command*, I would store an intention and its arguments as inspectable data, suitable for persistence with a versioned format. For *Visitor*, I would write one function per traversal over the same variants.

The choice depends on who extends the program. With [Gleam's exhaustiveness checks](https://gleam.run/news/v0.33-exhaustive-gleam/), adding a variant forces a review of traversals that leave cases uncovered. A wildcard can hide exactly that work. [Clojure protocols](https://clojure.org/reference/protocols) let external code extend existing types and dispatch on the first argument's type. That openness helps third-party adapters. In Aiv it would require bounding which implementations each operation can invoke to compute effects and permissions.

### 3. Elm and the RealWorld article editor

[Richard Feldman's editor](https://github.com/rtfeldman/elm-spa-example/blob/master/src/Page/Article/Editor.elm#L339-L376) transitions to `Saving` and returns a `Cmd` that will produce `CompletedEdit`. The [view disables the button](https://github.com/rtfeldman/elm-spa-example/blob/master/src/Page/Article/Editor.elm#L140-L160). The [Elm runtime](https://guide.elm-lang.org/effects/) executes the request and returns a message. This separates the local transition from the external interaction. Another tab could still send the same change.

For Aiv I would define an outbound port such as `CommitPublication(chapter, revision, expectedVersion)`. Given the current first-order restriction, I would select a module implementation at compile time and check its permissions separately. The test and persistent adapters must pass the same conflict test. A test adapter that always accepts preserves the signature while losing the port's essential behavior.

## Decide, record, and recover

### 4. Equinox in F# and a pitfall you can reproduce by hand

In [Favorites](https://github.com/jet/equinox/blob/4ec58b7743990b0f89706390bcbf1ab4ba366207/samples/Store/Domain/Favorites.fs#L32-L61), `decideFavorite` avoids repeated additions and `fold` rebuilds state using a local mutable dictionary. The interface returns a new array. This illustrates how to encapsulate mutation inside a transformation. [Equinox optimistic concurrency control](https://github.com/jet/equinox/blob/4ec58b7743990b0f89706390bcbf1ab4ba366207/DOCUMENTATION.md#L1234-L1237) may rerun the decision after a conflict. Sending email inside that function risks duplicates even when only one write succeeds.

The [guide's abbreviated version](https://github.com/jet/equinox/blob/4ec58b7743990b0f89706390bcbf1ab4ba366207/DOCUMENTATION.md#L602-L619) contains a counterexample. Its `Removed id` branch applies `List.filter (is id)`, where `is` checks equality. [The filter keeps matches](https://fsharp.github.io/fsharp-core-docs/reference/fsharp-collections-listmodule.html#filter). With favorites A and B, removing A would leave only A. The full example in the same commit uses `dict.Remove` correctly. The mistake is confined to the illustration. A test checking only that one item remains would pass. It must check that **B** remains. The agent should receive that property alongside the signature.

### 5. Commanded in Elixir and separate reads

In [Commanded aggregates](https://commanded.hexdocs.pm/aggregates.html), `execute/2` may reject a command and `apply/2` incorporates an accepted fact. An [Ecto projection](https://commanded.hexdocs.pm/read-model-projections.html) builds a queryable representation. The [dispatch contract](https://commanded.hexdocs.pm/commands.html) allows waiting for consumers configured for strong consistency. Waiting adds latency and can time out after the command has succeeded.

A publication page should distinguish “published, indexing pending” from “publication rejected.” Readers requiring immediate visibility can wait for their view to reach the committed version. In Aiv, marking a function `query` restricts its effects. The age of its response remains unspecified.

### 6. Commanded's transfer manager

The [transfer example](https://commanded.hexdocs.pm/process-managers.html) correlates each event with an instance through `transfer_uuid`. After withdrawal it requests a deposit. The manager dispatches commands before saving its new state and acknowledging the event. A crash in between requires handling redelivery. I would use a stable identity per transfer and step, with persistent deduplication at the receiver.

This coordinator provides part of a saga. It leaves open what happens if the destination account permanently rejects the deposit. After a lost reply, first determine whether the credit went through. An automatic refund might credit the money twice. The [original compensation approach](https://www.cs.cornell.edu/andru/cs711/2002fa/reading/sagas.pdf#page=1) corrects the business outcome while allowing others to observe intermediate changes. An editor can withdraw a chapter but cannot undo someone's reading it.

### 7. Erlang/OTP and RabbitMQ

[`gen_statem`](https://www.erlang.org/doc/system/statem.html) distinguishes control state from data. A real state transition reactivates postponed events and cancels the previous state's timeout. If “awaiting approval” lives in a data field while control state stays unchanged, editing the field alone will not trigger those rules.

In [RabbitMQ quorum queues](https://www.rabbitmq.com/docs/quorum-queues), [`rabbit_fifo`](https://github.com/rabbitmq/rabbitmq-server/blob/main/deps/rabbit/src/rabbit_fifo.erl#L301-L316) receives time in operation metadata. [Ra](https://github.com/rabbitmq/ra/blob/main/docs/internals/STATE_MACHINE_TUTORIAL.md#effects) allows returning actions the leader normally attempts. Replicas must apply deterministic transitions and [coordinate version changes](https://github.com/rabbitmq/ra/blob/main/docs/internals/STATE_MACHINE_TUTORIAL.md#L411-L454). Aiv can adopt the local technique of passing time as data. Replicating decisions would also require a protocol establishing order and version.

## Three precedents for effects

### 8. Haskell and transactional memory

[GHC's STM](https://ghc.gitlab.haskell.org/ghc/doc/libraries/base-4.22.0.0-inplace/GHC-Conc-Sync.html#v:atomically) composes operations on transactional variables. `atomically` executes the composition in `IO`. The transaction may run repeatedly. The [`unsafeIOToSTM` warning](https://ghc.gitlab.haskell.org/ghc/doc/libraries/base-4.22.0.0-inplace/GHC-Conc-Sync.html#v:unsafeIOToSTM) explains the danger of introducing external effects. For Aiv the key distinction is between repeatable and irreversible operations. In-memory atomicity also leaves recovery after process loss unsolved.

### 9. Koka and the effect of a function argument

In [Koka](https://koka-lang.github.io/koka/doc/book.html#why-effects) the effect of `map` depends on the function it applies. Effect rows express this relationship in the signature. Koka also distinguishes possible exceptions and divergence. [Aiv's analysis](../../tools/cli/src/effects.rs) propagates sets along direct calls and rejects function arguments it cannot verify. `pure` excludes modeled effects, including `Abort`, without proving termination. A general Koka-style `map` would require representing and instantiating effect variables and explaining to the agent which argument introduced a write.

### 10. Effekt and captured capabilities

[Effekt](https://effekt-lang.org/tour/captures) distinguishes computations passed to another function from values that can be stored. To turn a computation into a value, it records captured capabilities in the type and checks their scope. The distinction between these categories and the capture rules add complexity. If Aiv let a function return a closure retaining access to an expired transaction, knowing its `Write` effect would be insufficient. We would also need to check that access remains valid. Revocation of an editorial permission in another service would still require a runtime check.

## Evolving a decision without rewriting the past

Suppose a chapter is the aggregate, revisions are immutable, and each revision may be published only once. A new revision replaces the previous candidate. A person can approve a revision and an authorized editor can publish it. The second version of the policy requires two distinct approvers. This pseudocode omits other commands and events. Approvals come from trusted state.

```text
decide(state, Publish(revision), policy)
  if revision != state.candidate               return Error(Stale)
  if contains(state.published, revision)       return Error(AlreadyPublished)
  people = distinct(state.approvers[revision])
  if count(people) < policy.minimum            return Error(MissingApprovals)
  return Ok(Published(revision, policy.id))

evolve(state, Published(revision, _))
  return recordPublication(state, revision)

rebuild(initial, history)
  state = initial
  for event in history ordered by aggregate version
    state = evolve(state, event)
  return state
```

Success from `decide` proposes an event. Only a commit adds it to history. `evolve` must accept every valid historical event. If the first format lacked a policy identifier, an [upcaster like Commanded's](https://commanded.hexdocs.pm/Commanded.Event.Upcaster.html) could translate it to `UnknownPolicy`. Assigning today's policy would invent information. An unreadable record should fail explicitly during reconstruction before invoking the transition.

I would test the following properties in the extended example.

1. A history containing one approval and publication of revision 7 under the first policy still shows revision 7 as published. Reusing `decide` during reconstruction under the new policy would erase that fact from the view. Reconstruction must also avoid resending announcements.
2. On revision 8, two approvals from one person count as one. The earlier approval of revision 7 is ineligible. Two distinct people allow a proposed change.
3. Two different requests see aggregate version 12 and propose publishing revision 8. Only one can commit against version 12. The other receives a conflict and must read again. If the first reply went missing, resubmitting its identifier with identical data should recover the stored outcome.

For the third test, start with a current-state adapter that updates conditionally on identity, revision, and version. [PostgreSQL documents](https://www.postgresql.org/docs/18/transaction-iso.html) how it reevaluates a concurrently updated row's predicate under `Read Committed`. Approvals and authorization must still hold at commit. A chapter version alone cannot cover external revocations. When a notification is required, store the change and pending notification in [one transaction](https://docs.aws.amazon.com/prescriptive-guidance/latest/cloud-design-patterns/transactional-outbox.html) and prepare the consumer for duplicates.

Today [Aiv's example](../../examples/chapters/src/narrative/publish.aivl) checks a key before writing to the [private process dictionary](../../runtime/beam/aiv_rt.erl). I verified with `aivk context narrative/publish examples/chapters --json` that [the available context](../../tools/cli/src/context.rs) offers `put(String, String)` with effect `Write`. I would try replacing that direct permission with access to the specific commit operation. Give the agent the error variants, retry conditions, and three tests above. These contracts would let us evaluate whether the agent can find the correct implementation with less context. The precedents studied here do not measure that benefit for Aiv.
