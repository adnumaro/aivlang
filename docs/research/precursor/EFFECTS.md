# Effects and capabilities for chapter publication

A design proposal for the language built on Gleam. Blocks marked `text` show proposed syntax. The [Gleam prototype](README.md) checks imports, types and opaque constructors. It does not yet implement the effects, captures or permit consumption described here.

## Design decision

The web component can **request publication**. The service can **execute the operation**. The store holds the connection and the authority to write. The user must have permission to publish that specific revision in that project.

The compiler would track four distinct properties of functions.

| Property | Question | Example |
|---|---|---|
| Return type | What does the caller receive? | `Result<Receipt, PublishError>` |
| Possible effects | What might happen during execution? | `Write<Chapter>` |
| Required capabilities | What authority must the caller supply? | `Invoke<PublishChapter>` |
| Captures | Which resources travel inside a returned or stored value? | A closure that retains `tx` |

A capability is a reference that enables an operation. Writing a type name in the source cannot create that reference. Trusted setup code supplies capabilities when each component starts. The application checks user authorization on every request.

## 1. Public contract and distribution of authority

```text
operation PublishChapter(session, chapter_id, expected_revision)
  -> Result<Receipt, PublishError>
  ! { Read<Membership>, Read<Chapter>, Write<Chapter>, Stage<ChapterPublished> }

component Web
  receive Invoke<PublishChapter>

component Narrative
  implement PublishChapter
  receive PublicationStore

component PublicationStore
  receive ChapterTransaction
```

`Invoke<PublishChapter>` authorizes calls only to the exposed operation. The compiler generates its signature from the contract and preserves the declared effects. The web component knows a write may occur. Only the adapter has the resource needed to perform the write. The code that connects the components lies outside the editing scope of the agent implementing the endpoint.

For ordinary calls, the caller must supply the capabilities the function requires. At a component boundary, the caller supplies the invocation capability. The compiler checks the service body separately against the resources the service received. A service cannot hide a network effect behind an operation declared as a read.

## 2. Inference rules

- **Internal functions.** The compiler infers their effects. Sequences of expressions and alternative branches accumulate the union of possible effects. For recursive functions the compiler repeats the calculation until the sets stabilize.
- **Public interfaces.** The declaration sets an upper bound. The effects inferred from the body must form a subset. Calls from another component use the public contract even if the current implementation does less.
- **Function policy.** A pure function allows the empty set. A query allows only declared reads. A command allows the listed effects. Declaring an additional effect grants no capability. The rules also apply to helpers.
- **Failures.** Recoverable business errors travel in `Result`. An explicit failure such as `panic` counts as `Abort`. The absence of modeled effects proves neither termination nor bounded memory use.
- **Required operations.** A permitted effect may never occur. To require every publication to record an event, the store offers a single commit operation that makes both changes and produces an opaque receipt. The guarantee depends on the adapter's transactional implementation.

A shorthand could refer by operation name to an effect set declared once. The agent would see the details on inspection or in a diagnostic.

```text
endpoint post(session, id, revision)
  using publisher: Invoke<PublishChapter>
  ! PublishChapter.effects
{
  publisher(session, id, revision)
}
```

### Functions that take or return functions

```text
map(xs: List<A>, f: fn(A) -> B ! e) -> List<B> ! e
```

The variable `e` preserves the effects of the supplied function. Applying `map` to a pure normalization function is pure. Applying it to a function that sends email adds `Send<Email>`. The [Koka book illustrates this principle with map](https://koka-lang.github.io/koka/doc/book.html).

Creating a closure that holds a reference does not execute the operation. The type must retain the capabilities and scopes the closure captures. The checker tracks these captures through tuples, records, aliases and generic functions. A closure that captures a transaction cannot outlive it. A closure that captures a single-use permit cannot be passed to a `map` that might call it repeatedly. [Scala explores a related form of capture checking](https://docs.scala-lang.org/scala3/reference/experimental/capture-checking/basics.html).

## 3. Transaction-scoped permits

```text
implement PublishChapter(session, id, expected_revision)
  using store: PublicationStore
{
  store.transaction { tx =>
    let permit = tx.authorize_publish(session, id, expected_revision)?
    tx.commit_publish(move permit)
  }
}
```

Each transaction introduces a fresh scope `t`. Only the adapter can issue a `Permit<PublishChapter, t>`. The permit preserves the authenticated identity, project, chapter and revision that passed verification. The commit operation extracts data from the permit, leaving no second identifier that could point to a different chapter.

- The permit is **affine**. It can be dropped on cancellation and consumed at most once. Moving it invalidates the original value and any incompatible use through aliases. After a branch, the permit can be used again only if it remains available on every path reaching that point.
- Neither the transaction nor the permit can escape the scope, be converted to bytes, be stored in global state or be sent to an actor. Long-lived service references have their own delegation policy.
- The store must ensure that authorization and revision remain current at commit time, using a transaction strategy that also covers membership. It must condition the change on the expected revision and reviewed state, record the event in the same transaction and resolve retries by idempotency key. A new request may receive a new permit.
- `Stage<ChapterPublished>` means storing the pending event. A separate worker holds the capability to send it. Delivery may repeat and the consumer must tolerate duplicates.

## 4. Actors, libraries and external code

Submitting work requires a capability bound to a specific protocol. Sending a write request counts as delegating a write, which a query cannot do. The task inherits none of the sender's local resources. The actor receives its own capabilities at startup and rechecks permissions that must still hold.

The restricted profile rejects external operations with unknown effects. A library declaring `@external` requires a trusted adapter with an explicit contract. [Gleam trusts external signatures](https://tour.gleam.run/advanced-features/externals/). From that annotation alone, the compiler cannot establish what arbitrary Erlang or Rust code will do. Untrusted code requires isolation and permissions enforced by the execution environment.

## 5. Experiments behind the design

We tested two changes in temporary copies of the example with Gleam 1.19.2 and the prototype architecture checker. Both variants compiled without warnings, passed the import check and ran on BEAM.

**Unintentional delegation.** We added this function to [publish.gleam](src/narrative/publish.gleam).

```gleam
pub fn operations() {
  #(store.prepare, store.commit)
}
```

In [web.gleam](src/web.gleam), we replaced the call to `publish.run` with code that retrieved both functions and repeated the same calls and error handling as `run`. The web component could direct both phases without importing the store. The store's user checks remained active. The proposal would block the undeclared export and require the storage capability to execute the operations, even when received as values.

**Reuse.** We added these assertions to [precursor.gleam](src/precursor.gleam) after creating `permit`.

```gleam
let assert Ok(first) = store.commit(db, permit)
let assert Ok(second) = store.commit(db, permit)
let assert True = first == second
```

The program computed two successful results from the same immutable snapshot. No persistent writes took place. An affine permit should trigger an error at the second call. The existing test against the updated state remains necessary to verify runtime retries.

## 6. Implementation order

1. Add public operations to the architecture policy and prohibit exporting functions outside that contract. Protect the manifest through the integration process.
2. Infer closed sets of effects for direct calls on the typed syntax tree. Reject unknown effects in restricted code. Show the shortest call path explaining the diagnostic.
3. In the proposed fork, extend [Gleam's function type](https://github.com/gleam-lang/gleam/blob/v1.19.2/compiler-core/src/type_.rs#L102-L107) and inference to preserve effects, requirements and captures. The existing [purity analysis](https://github.com/gleam-lang/gleam/blob/v1.19.2/compiler-core/src/type_/expression.rs#L74-L122) serves warnings. Version the metadata and invalidate dependents when contracts or policies change.
4. Introduce scopes and affine consumption only for sensitive resources. Test escapes through closures, branches, messages, aliases and reuse. Separately verify revocation, races, retries and event delivery against a persistent store.
