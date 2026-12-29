# Local lifetimes and single-use votes

> **Frozen at 0.3.0-dev.15.** This chapter describes that version and gets no more changes. For the current version read [aiv/protocol](../guide/modules/aiv-protocol.md).

The 0.4 experiment runs on the resolved Aiv syntax tree. Opt in by granting `aiv/protocol` in the protected manifest. It applies to ordinary checking, scoped edits, building and execution. Keep that grant and the acceptance cases outside the author's patch. A grant change can remove the additional obligation.

## A transaction that must finish once

[The checked reservation](../../examples/protocol/src/reserve.aivl) runs on the typed transaction host. The record is already available as immutable data. The handle controls the final vote.

```aiv
main key next Reservation prior =
  let t = protocol.begin(next)
  key != "" && protocol.inspect(t,valid) -> protocol.commit(t)
  _ -> protocol.cancel(t,"invalid")
```

- In a protocol project the typed transaction entry must begin exactly once on its second argument. A substituted record, recursive call to the entry, unbound vote, hidden commit or second terminal step is rejected. Each returning branch must resolve the same transaction. The host still owns persistence, authorization and retries.
- For a direct condition use `valid(next)`. For a synchronous check pass the name of a pure function, as in `protocol.inspect(t,valid)`. The library calls it immediately, once. The compiler attributes its body, indirect effects, discarded results and call grants to the caller. P007 refuses a function written in place, because a function is no value.
- A named loan uses `let b = protocol.borrow(t)` and `protocol.read(b)`. Read returns the immutable record. The handle itself cannot escape through a container, helper or return value. Multiple local reads are allowed. This checks authority over a vote, without conferring secrecy on the proposed data. It makes no guarantees about reference counting or memory ownership in BEAM.

The [embedded library](../../tools/cli/src/protocol.rs) supplies nominal types that only it can build. The [lifetime pass](../../tools/cli/src/protocol/check.rs) keys handles by resolved binding locations and compares remaining live sets at branch joins. Compiler-inferred identities survive import aliases and shadowing. State changes belong in sequenced bindings, direct statements or case subjects. A helper can operate on data. It cannot consume the caller's authority. Merely returning `Commit` leaves the obligation unresolved. An always-affirmative rule that consumes its handle legally can still violate the product requirement.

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
answer generation current =
  let old = protocol.open("screen",generation)
  let fresh = protocol.reopen(old)
  let ticket = protocol.ask(fresh)
  let outcome = protocol.reply(fresh,ticket,current,"applied")
  let closed = protocol.close(fresh)
  outcome
```

`reply` consumes the request. `drop` cancels one pending request. `close` and `reopen` invalidate all requests for that original view, even when a new one has the same key and numerical generation. The compiler rejects mismatched handles and known unequal literal generations. At runtime a mismatch with the supplied current generation returns `Error(Expired)`. The example accepts generation 5 after reopening generation 4 and rejects a late answer for generation 4.

The caller must supply a trustworthy current generation at the point of use. There is no cross-process freshness proof, draining of an existing mailbox, asynchronous capability transport or atomic link to a changing external screen. These checks cover one invocation and its synchronous callbacks. They assume the approved manifest and host. They neither prove termination nor protect against a caller fabricating its own current generation.

## Reproduce the checks

```sh
bin/aivk protocol examples/protocol --json
bin/aivk teach reserve.main examples/protocol
bin/aivk ticket reserve.main examples/protocol
bin/aivk discover reserve.main examples/protocol --from 'Transaction(next)' --to Bool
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

The operation card from `teach` and the Markdown in `ticket` include the resolved signature of a named callback once, using its imported spelling. In the reservation example that is `valid(Reservation)->Bool`. The line adds 25 bytes and 6 o200k tokens to a card of 478 bytes and 110 tokens. The test removes that line to measure the difference. The predicate body remains outside the card.

The card uses only checked references. The direct call graph still records `aiv/protocol.inspect`. Passing `valid` as a value cannot satisfy a protected requirement to call `reserve.valid` directly. The tests reject that substitution with `D001` and an unauthorized predicate with `A010`.

## Cost of the guarantee

One local developer run used the debug Kit in a new process per check, with two warmup cycles and twelve measured cycles rotating four variants. The clock includes startup, manifest and source reads, type and effect checking and the extra library when enabled. Tokens count only the edited Aiv module with o200k_base. No author model or billable completion was used.

| Variant | Tokens | Median check in ms |
|---|---:|---:|
| Ordinary typed vote, no protocol | 42 | 10.16 |
| Direct condition with protocol | 54 | 13.83 |
| Immediate inspection with protocol | 57 | 14.07 |
| Explicit loan and read with protocol | 64 | 13.61 |

The tokens are those of the [current test](../../tools/cli/tests/protocol.rs). **Failed attempt.** A first draft took a separate loan for immediate inspection, which the rule does not need. All four observations below are sorted microseconds from the same run.

```text
ordinary 9499 9640 9728 9826 9869 10060 10265 10387 10527 10597 10663 10986
direct 13023 13248 13257 13417 13582 13816 13851 14046 14308 14371 14426 15266
inspect 12904 13266 13878 13889 14005 14013 14122 14134 14149 14217 14271 15344
loan 13029 13311 13382 13403 13593 13604 13608 13688 13767 14318 14553 14687
```

Use the ordinary vote when the host already supplies the required guarantee. Retain the opt-in protocol for teams that need explicit single-use authority or scoped callbacks. Compare unseen edits and total repair cost before assuming the extra syntax pays for itself.
