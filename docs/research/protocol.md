# Local lifetimes and single-use votes

The 0.4 experiment runs on the resolved Aiv syntax tree. Opt in by granting `aiv/protocol` in the protected manifest. It applies to ordinary checking, scoped edits, building and execution. Keep that grant and the acceptance cases outside the author's patch. A grant change can remove the additional obligation.

## A transaction that must finish once

[The checked reservation](../../examples/protocol/src/reserve.aivl) runs on the typed transaction host. The record is already available as immutable data. The handle controls the final vote.

```aiv
main key:String next:domain.Reservation prior:Result(domain.Reservation,Nil) =
  let t = protocol.begin(next)
  key != "" && protocol.inspect(t,valid) -> protocol.commit(t)
  _ -> protocol.cancel(t,"invalid")
```

- In a protocol project the typed transaction entry must begin exactly once on its second argument. A substituted record, recursive call to the entry, unbound vote, hidden commit or second terminal step is rejected. Each returning branch must resolve the same transaction. The host still owns persistence, authorization and retries.
- For a direct condition use `valid(next)`. For a synchronous check pass a pure named function or `protocol.inspect(t,fn(row){ row.seats <= limit })`. The library calls the callback immediately, once. Captured ordinary values are allowed. The compiler attributes the body, indirect effects, discarded results and call grants to the caller. Returning a closure remains forbidden.
- A named loan uses `let b = protocol.borrow(t)` and `protocol.read(b)`. Read returns the immutable record. The handle itself cannot escape through a closure, container, helper or return value. Multiple local reads are allowed. This checks authority over a vote, without conferring secrecy on the proposed data. It makes no guarantees about reference counting or memory ownership in BEAM.

The [embedded library](../../tools/cli/src/protocol.rs) supplies nominal opaque types. The [lifetime pass](../../tools/cli/src/protocol/check.rs) keys handles by resolved binding locations and compares remaining live sets at branch joins. Compiler-inferred identities survive import aliases and shadowing. State changes belong in sequenced bindings, direct statements or case subjects. A helper can operate on data. It cannot consume the caller's authority. Merely returning `tx.Commit` leaves the obligation unresolved. An always-affirmative rule that consumes its handle legally can still violate the product requirement.

## Move a handle

An ordinary non-final local `let` can move a transaction, loan, view or request into one new binding. This is a static transfer. The earlier name loses authority. The compiler tracks outstanding loans and requests across a move of their owner, even under shadowing. In a typed transaction, the following body moves the transaction while a loan is live.

```aiv
  let t = protocol.begin(next)
  let b = protocol.borrow(t)
  let owner = t
  let data = b
  key != "" && valid(protocol.read(data)) -> protocol.commit(owner)
  _ -> protocol.cancel(owner,"invalid")
```

Reusing `t` or `b` now fails with L003. A move cannot create a second binding through a pattern, give authority to a helper or hide a handle inside a nested block's returned binding. Guard expressions reject handles inside lists, tuples and constructors. A request still needs the view that issued it. Closing or reopening the moved view invalidates earlier requests. The static `protocol --json` inventory records a `move` with its source binding, destination and operation offset. No new runtime representation or move keyword is needed.

## A reopened view

The [executable view](../../examples/protocol/view/src/main.aivl) models two revisions of the same screen. Each view is a distinct local capability. Each request belongs to exactly one view.

```aiv
answer generation:Int current:Int =
  let old = protocol.open("screen",generation)
  let fresh = protocol.reopen(old)
  let ticket = protocol.ask(fresh)
  let outcome = protocol.reply(fresh,ticket,current,"applied")
  let closed = protocol.close(fresh)
  outcome
```

`reply` consumes the request. `drop` cancels one pending request. `close` and `reopen` invalidate all requests for that original view, even when a new one has the same key and numerical generation. The compiler rejects mismatched handles and known unequal literal generations. At runtime a mismatch with the supplied current generation returns `Error(protocol.Expired)`. The example accepts generation 5 after reopening generation 4 and rejects a late answer for generation 4.

The caller must supply a trustworthy current generation at the point of use. There is no cross-process freshness proof, draining of an existing mailbox, asynchronous capability transport or atomic link to a changing external screen. These checks cover one invocation and its synchronous callbacks. They assume the approved manifest and host. They neither prove termination nor protect against a caller fabricating its own current generation.

## Reproduce the checks

```sh
bin/aivk protocol examples/protocol --json
bin/aivk teach reserve.main examples/protocol
bin/aivk ticket reserve.main examples/protocol
bin/aivk discover reserve.main examples/protocol --from 'protocol.Transaction(next)' --to Bool
bin/aivk run examples/protocol/view
cargo test --locked --test protocol -- --test-threads=1 --nocapture
```

The report is a static inventory, including alternative paths. Byte offsets point to operations, handle bindings, original handles and the request consumed by a reply. Runtime votes and independently checked state are still needed to prove an actual outcome.

| Code | Obligation |
|---|---|
| L001 | Bind the single vote to the proposed record in the typed entry |
| L002 | Keep a handle local and sequence changes explicitly |
| L003 | Use live handles, current views and terminal votes |
| L004 | Resolve all obligations at return and leave equal live sets at joins |
| L005 | Keep functions holding protocol handles pure |

Earlier type, effect and result checks may reject a program before the lifetime pass. The [test suite](../../tools/cli/tests/protocol.rs) exercises 35 invalid variants across transaction binding, loan escapes, effects, stale or reused requests and unequal paths. All were rejected, including a borrowed handle inside a generic helper's tuple and a nested callback guard. Four valid implementations produced identical decisions for seat counts 0, 1, 8 and 9 on BEAM. Further tests cover authorized discovery, import aliases, scoped edits and explicit cancellation. Moving a handle to another local variable works and a fifth implementation reproduces those four votes. Delegating the terminal vote to a helper is still excluded. Another 27 invalid variants cover moved names, branch and view lifetime, nested final bindings and container guards. **Failed attempt.** A first version of the check rejected two valid transfers, and nine of these variants passed a first version of the last two paths. These hand-selected cases give no population-level error rate.

## What the author sees

The operation card from `teach` and the Markdown in `ticket` include the resolved signature of a named callback once, using its imported spelling. In the reservation example, including `valid(domain.Reservation)->Bool` takes the card from 314 to 346 bytes and from 68 to 75 o200k tokens. The test removes that line to measure the difference. It checks that an unused helper disappears when a literal callback replaces the named predicate. The predicate body remains outside the card.

The card uses only checked references. The direct call graph still records `aiv/protocol.inspect`. Passing `valid` as a value cannot satisfy a protected requirement to call `reserve.valid` directly. Three additional controls reject that substitution with `D001` and reject an unauthorized predicate with `A010` both when named directly and when called inside a literal callback.

## Cost of the guarantee

One local developer run used the debug Kit in a new process per check, with two warmup cycles and twelve measured cycles rotating four variants. The clock includes startup, manifest and source reads, type and effect checking and the extra library when enabled. Tokens count only the edited Aiv module with o200k_base. No author model or billable completion was used.

| Variant | Tokens | Median check in ms |
|---|---:|---:|
| Ordinary typed vote, no protocol | 60 | 10.16 |
| Direct condition with protocol | 69 | 13.83 |
| Immediate inspection with protocol | 72 | 14.07 |
| Explicit loan and read with protocol | 79 | 13.61 |

The first draft needed a separate loan for immediate inspection and cost 80 tokens. Removing that unnecessary binding brought it to 72. All four final observations below are sorted microseconds from the same run.

```text
ordinary 9499 9640 9728 9826 9869 10060 10265 10387 10527 10597 10663 10986
direct 13023 13248 13257 13417 13582 13816 13851 14046 14308 14371 14426 15266
inspect 12904 13266 13878 13889 14005 14013 14122 14134 14149 14217 14271 15344
loan 13029 13311 13382 13403 13593 13604 13608 13688 13767 14318 14553 14687
```

Use the ordinary vote when the host already supplies the required guarantee. Retain the opt-in protocol for teams that need explicit single-use authority or scoped callbacks. Compare unseen edits and total repair cost before assuming the extra syntax pays for itself.
