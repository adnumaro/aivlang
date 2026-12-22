# Outbound calls and unknown outcomes

**Unreleased.** An external service can time out, answer with an unexpected body or fail with a status that nobody foresaw. The request may still have worked. Aiv gives that situation a type. Every outbound call returns one of four outcomes, and the compiler accepts it only where `Unknown` stays visible.

This work covers two items of the [parallel service research](roadmap.md#parallel-service-research). Every trial uses synthetic data and a local provider. No real provider was contacted.

## Approve a destination

Outbound traffic is denied by default. Declare the destination, then grant it to one module. This is the [console example](../../examples/outbound/aiv.toml).

```toml
[modules.orders]
exports = ["place", "find"]
grants = ["Http<shop>"]

[outbound.shop]
host = "shop.example.com"
timeout_ms = 2000
max_bytes = 4096
secret_env = "SHOP_TOKEN"
keep = ["request-id"]
error = "Problem"

[outbound.shop.types]
Status = ["accepted", "shipped"]
Order = ["id:String", "status:Status", "units:Int"]
Problem = ["code:String"]

[outbound.shop.calls.place]
method = "POST"
path = "/v1/orders"
headers = { idempotency-key = "key" }
inputs = ["key:String", "sku:String", "units:Int"]
reply = "Order"
refuse = [409]
```

The Kit generates `shop.place(key, sku, units)`. No function accepts a host, a method or a header name. A declaration approves nothing by itself. The calling module needs the `Http<shop>` grant, and every public operation on the path declares the effect. Review the table with `aivk inspect PROJECT --json`. Use `aivk teach --outbound` for a short card.

## Declare what you expect

The operator describes the answers that the product understands. Everything else arrives as `Unknown`.

| Declaration | Meaning |
|---|---|
| `Status = ["accepted", "shipped"]` | A closed set. The program receives constructors such as `shop.Accepted`. Another text makes the reply unknown. |
| `Order = ["id:String", ...]` | A record. Fields use `String`, `Int`, `Bool`, `List(T)` and other declared types. |
| `"order:String@metadata.order"` | A field at another place in the body. It also places an input there. |
| `"code:String?@error.code"` | An optional field. It arrives as `Result(String, Nil)`. JSON null and an absent key mean the same. |
| `accept = [200]` | Statuses that carry the reply. 200 is the default. |
| `refuse = [402]` | Statuses that carry the record named by `error`. |
| `keep = ["request-id"]` | Response headers that accompany every outcome with a response. |
| `fixed = { api-version = "2026-11-01" }` | Request headers with a constant value. |
| `body = "form"` | Form encoding for request bodies. `metadata.order` becomes `metadata[order]`. JSON is the default. |

Each input has exactly one place: a segment or query value in the path, a header or the body. The compiler rejects unresolved types, cycles, repeated constructors and two inputs for one place with N101.

## Read the outcome

```aivl
describe result = case result
  outbound.Answered(shop.Order(id, _, _), _) -> f"order $id"
  outbound.Refused(_, shop.Problem(code), _) -> f"refused $code"
  outbound.Unsent(_) -> "not sent"
  outbound.Unknown(_, _) -> "unknown"
```

| Outcome | The host saw | Did the request leave? |
|---|---|---|
| `Answered(reply, kept)` | An accepted status and a body that matches the declaration | Yes |
| `Refused(status, refusal, kept)` | A declared refusal status and a body that matches `error` | Yes |
| `Unsent(reason)` | `Denied`, `Unreachable` or `Tls` before the first byte of the request | No |
| `Unknown(cause, kept)` | Anything else after sending could start | Perhaps |

The cause is `Timeout`, `Interrupted`, `TooLarge`, `Unexpected` or `Status(Int)`. A declined card is `Refused` with its code. A broken service is `Unknown` with status 503. A 402 page from a proxy is `Unknown` too, because its body is not the declared error.

Only the host can decide the row. It knows whether application bytes left. The worker that holds the connection asks its caller for permission after it verified the peer, and a failure before that permission is `Unsent`. Read a kept header with `outbound.header(kept, "request-id")`.

## Unknown needs its own row

Gleam already requires every constructor or a wildcard. The wildcard is the problem. It lets an author write "everything else is a failure", and a timeout recorded as a failed payment is how a customer pays twice.

```text
T005 · This row also matches outbound.Unknown. Add the row outbound.Unknown(_, _)
before it and decide what an unanswered request means.
```

An outcome has three uses. The compiler rejects every other one with T005.

1. A `case` matches it and has a row for `Unknown`.
2. A call passes it to a parameter that is declared as `outbound.Outcome(reply, refusal)`.
3. A function returns it.

A `let` can give it a name first. The name must then reach one of the three uses **on every path**. This function is rejected, because the first row answers without looking.

```aivl
rush key units!Http<shop> =
  let r = shop.place(key,"s",units)
  units > 5 -> "failed"
  _ -> describe(r)
```

The rule needs no list of forbidden tricks. A guard such as `_ if r == ...`, a comparison, a tuple whose other field is read later, a list, a `Result`, a declared type that stores the outcome, a generic helper, an ignored parameter and a discarded call are all outside the three uses. A wildcard is valid only after a complete `outbound.Unknown(_, _)` row without a guard. It then covers the remaining outcomes.

**Limit of the guarantee.** The compiler makes the author decide. It cannot judge the decision. This row compiles and is wrong.

```aivl
outbound.Unknown(_, _) -> failed(p,"assumed")
```

An independent test catches it. The [oracle](../../tools/cli/tests/delivery/oracle.aivl) reports `doubt` for this change. The queue described below also records what the host saw, whatever the program concluded.

## What the host checks

The [client](../../packages/outbound/client.hrl) runs in the trusted host. The compiler embeds one plan per approved call.

1. Build the request. An empty path value, a dot segment, a control character in a header or invalid UTF-8 stops here.
2. Resolve the name. Refuse the call if any answer is a loopback, private, link-local, metadata, multicast or other [special-purpose address](https://www.iana.org/assignments/iana-ipv4-special-registry/iana-ipv4-special-registry.xhtml). Connect to the address that was checked, without a second lookup.
3. Require TLS 1.2 or 1.3. Verify the chain, the validity dates and the host name.
4. Send once. The host never follows a redirect and never repeats a request, whatever its method.

`timeout_ms` covers all steps together. `max_bytes` bounds the reply. A test destination sets `test_loopback = true`. It reaches loopback addresses and nothing else, so a test manifest cannot contact a real provider and a production manifest cannot be pointed at the local machine.

`secret_env` names an environment variable. The host sends its value as a bearer token. The compiler never reads the value and rejects names that start with `AIV_` or `ERL_`, toolchain variables and the storage key. Two artifacts built with different values have identical members. A reply that repeats the token in a declared text is `Unknown`, including a JSON-escaped spelling. A kept header that repeats it is dropped. The host cannot recognize a transformed copy such as Base64. By default it trusts the system roots. Set `AIV_OUTBOUND_CA_FILE` to an absolute PEM path to trust only those roots.

## Deliver a committed decision

A console program can lose an `Unknown` when it stops. Connect the call to the [existing dispatcher](dispatch.md) to make it durable. The program commits a decision to its ledger. `aivk dispatch` sends one approved call for each selected commit and records the outcome.

```toml
[dispatch]
on = "stage=Pending"
send = { call = "gateway.charge", key = "key", request = "adapter.charge", settle = "adapter.charged" }
lookup = { call = "gateway.search", key = "delivery", request = "adapter.search", settle = "adapter.found" }
deadline_seconds = 86400
```

`request` builds the input record from the committed value. `settle` reads the outcome and returns the next value. Both are pure. The checked entry votes on that value like on any other write. No module needs an `Http` grant, because the operator names the call and the host sends it. N201 reports the exact type that an operation needs. Use `aivk teach --queue` for a card.

```sh
aivk deploy examples/payments --postgres pay
aivk dispatch examples/payments --postgres pay --install aiv_sender
aivk dispatch examples/payments --postgres pay
```

The dispatcher already gives each commit a ticket, a keyed digest of the exact committed request. It stays the same after a restart and after a storage key rotation. The manifest names the input that carries it with `key`. The host writes the ticket there after `request` returns, so the program cannot send another value or leave it out. `request` also receives the ticket and can place it elsewhere, such as in metadata for a later search.

| Queue state | Reached when | What happens next |
|---|---|---|
| `pending`, `active` | Nothing left the host | Claim it. Each pass tries a ticket once, three times at most. |
| `sending` | The peer is verified and bytes may leave from now on | Wait for the lease. A crash here ends in `unknown`. |
| `sent`, `refused` | The conclusion is in the ledger | Final |
| `unknown` | The outcome was `Unknown` or the sender died | Look it up. Never send it again. |
| `escalated` | The deadline passed, or the conclusion was refused | A person decides |
| `cancelled` | A newer revision replaced the commit, or the commit is older than the queue | Never sent |
| `dead` | Three attempts ended before sending | The program receives `Unsent`, in the next pass if the last dispatcher died |

The durable `sending` mark is the important step. The host writes it after it verified the peer and before the first byte. Without it a crash could not be told apart from a delivery that never started.

**One commit is one request.** The host protects that in four places.

- A conclusion that keeps the selected tag is refused and escalated, even if the entry would accept it. Its new revision would get a new ticket, and the provider would take it for a new request.
- Only the current revision of a record is sent. The host checks this again just before the first byte. The program settles the current record, so an answer to an older revision would apply to a decision that no longer holds. A notification that must go out even after the record moved on does not fit this mechanism.
- A new queue ignores the commits that exist when it is installed. They receive new tickets, and nobody can tell whether an earlier queue sent them. The report counts them as `skipped`. Add `--include-history` to `--install` only when no earlier queue sent anything. A changed selector, call, dispatch key or record type also needs a new queue.
- `request` and `settle` run with a limit of one second and a bounded heap. An operation that never returns counts as no conclusion, and the delivery is escalated.

A client can still ask for a second request. If the entry lets it commit the selected tag again, that commit has its own ticket, also while an earlier delivery is `unknown`. Make the entry refuse that transition, as the example does.

A lookup must use GET. It settles a delivery only when its own outcome is `Answered` or `Refused` and the program concludes something new. `evidence --inbox` fails with Q503 while a delivery is escalated. Each pass lists up to 32 records for review with their key, ticket and state.

## The payments adapter

[examples/payments](../../examples/payments/aiv.toml) shows the general mechanism on a service that we do not control. It is a manifest and [pure decisions](../../examples/payments/src/adapter.aivl). The Kit contains nothing about payments. Its test provider behaves like a gateway: a version header, form bodies in, nested JSON out, coded errors and a request identifier.

- A lost reply, a 503, a missing record and a `processing` status that the manifest does not declare all start as `Unknown`. The lookup confirms the charge that exists and leaves the others open.
- Add `"disputed"` to the declared statuses and the check names the row that the adapter lacks.
- A charge for another order, amount or currency is not accepted as this payment.

## Admission questions

These are the [questions for admitting a feature](principles.md#questions-for-admitting-a-feature), answered for the `Unknown` outcome.

1. **Which problem does it prevent?** A request that worked is recorded as failed and sent again. The customer pays twice. The first version of this branch accepted `Error(_) -> failed(p)` and `aivk check` printed OK.
2. **What exactly does it prevent, and what remains?** Within the application's modules, an outcome can only be matched with a row for `Unknown`, passed to a parameter declared for it or returned, on every path. An independent review found three programs that passed an earlier version of this rule: a comparison in a guard, a tuple field and a branch that ignored the value. They are tests now. The rule does not judge the row. An explicit wrong row compiles, and so does a function that never returns.
3. **How will the AI know what to fix?** T005 points at the row, names the missing one and keeps every permission unchanged. `aivk teach --error T005` explains the consequence.
4. **What is derived and what does product engineering decide?** The host derives the outcome from the declaration and from what left the machine. The operator declares the expected answers, the lookup and the deadline. The author decides what an unknown result means for the product.
5. **Would a library or the Kit suffice?** No for the row check. A library type is what the first version had, and a wildcard absorbed it. The check needs types and control flow. The formats and the queue binding stay in a package and the Kit.
6. **What does it cost?** The row in the adapter takes 16 tokens, against 8 for the wildcard that hid the case (`o200k_base`). The rule is one [pass of 338 lines](../../tools/cli/src/outcome.rs). No trial with a fresh author has measured repairs or total cost.
7. **Who verifies the outcome when something fails?** The compiler checks the rows. The host owns the outcome. The queue keeps it as an independent signal, and a program that concluded something else ends in `escalated`. Missing evidence stays `unknown`.
8. **How will it evolve or be retired?** A new cause extends `Cause` without breaking a complete row. A fifth outcome would break every adapter on purpose. Revisit the rule if authors satisfy it by copying the failure row.

## A design that was removed

The first version answered the roadmap text literally. It added `aivk pay`, a `[payment]` table, a payment host with its own idempotency key, a fixed webhook format and three diagnostics. Its live trial passed: one charge per payment after lost replies, a killed host, competing processes and an expired key.

It was still the wrong place. The Kit serves the language, the compiler and the agent. Payments are one application. The [placement rule](principles.md#where-each-solution-belongs) sends a rule that depends on a family of applications to a library, adapter or profile. The version also missed the real problem. `Unknown` was only a constructor that the example's author had written, and the checker accepted a program that turned a timeout into a failure. It duplicated the dispatcher's tickets and recovery scan as well. The replacement keeps the tests and moves the guarantee into the client's type.

## Reproduce the checks

```sh
cargo test --locked --offline -p aivlang --test outbound --test delivery
just outbound-check
just delivery-check
```

- **[Row rules and approval](../../tools/cli/tests/outbound.rs).** Offline. 20 programs that would lose an unknown outcome, five that use one correctly, denials at check time, the address ranges with their neighbors, path and header injection, and the absence of the credential from ten Kit commands.
- **[Declarations](../../compiler/transition/src/outbound.rs).** Offline unit tests reject more than 50 malformed variants of one manifest.
- **[Local TLS provider](../../tools/cli/tests/outbound_tls.rs).** `just outbound-check` opens loopback sockets and starts an [Erlang provider](../../tools/cli/tests/outbound_tls/double.escript) with disposable certificates. It checks 52 calls against their exact outcome. Each write arrives once, and no refused destination receives a connection.
- **[Adapter and queue contract](../../tools/cli/tests/delivery.rs).** Offline. The oracle checks all stage pairs, causes and answers and detects ten planted defects.
- **[Live delivery](../../tools/cli/tests/delivery_postgres.rs).** `just delivery-check` needs a disposable PostgreSQL 19 and loopback sockets. Its eleven scenarios cover lost replies, a dispatcher killed during a charge, a crash between ledger and queue, three competing dispatchers, a deadline, an unreachable provider, a deliberately wrong program, a conclusion that asks for a second send, a withdrawn commit with a misplaced key, a reinstalled queue and a dispatcher that dies on its last attempt. The provider records one attempt and at most one charge per payment.

Four failures are worth keeping. The first test observer registered two names for one address in separate calls. The second call replaced the first name, and some concurrent calls ended before connecting. The provider's connection count made them visible. Later the queue's lease parameter reached PostgreSQL as a floating-point value that the embedded client does not encode. Every dispatch stopped with Q502 before sending anything. Finally the full suite rejected four new counters in the report of an ordinary inbox, which existing callers compare exactly. Only a queue for an external call prints them now. The fourth was a program that kept the selected tag after a lost reply. Without a lookup the second pass sent it again under a new key, and the provider recorded two charges for one payment.

## Limits

- The client supports IPv4, HTTP/1.1, JSON replies and bearer tokens. It has no proxy, client certificate, revocation check, connection reuse or rate limit. Inputs cannot be lists or optional.
- Direct calls run from a console entry. `[dispatch]` requires an edition 4 transaction without `[access]` or `[web]`, and one destination per namespace.
- An operator starts each pass. There is no schedule and nobody is notified of an escalation. No command closes an escalated delivery.
- A local client of an unguarded ledger is trusted. It can commit any stage that the entry accepts, including an outcome without the provider.
- The dispatcher now links pure application code when it delivers to a call. That code shares a process with the credentials. The separation is the compiler's purity check. A fault in the compiler or the code generator would expose them. Installation, inspection and cancellation still run without it.
- Each pass authenticates the whole history, like every dispatch.

**Left open.** Declared retries per call, signed inbound events, OpenAPI import, paging, OAuth and telemetry. Each provider signs events in its own way, so they need a general mechanism of their own. The outcome type and the declaration leave room for all of them.
