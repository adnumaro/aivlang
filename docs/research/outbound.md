# Outbound HTTPS and uncertain payments

**Unreleased.** An Aiv program can call a remote provider only through a destination that an operator declared in `aiv.toml`. The Kit generates one typed function per approved request. The host resolves, verifies, sends and bounds each call. A payment adds a durable record around that call, so a lost reply becomes a recorded fact instead of a guess.

This work covers two items of the [parallel service research](roadmap.md#parallel-service-research). Every trial uses synthetic data and a local provider. No real provider was contacted.

## Approve a destination

Outbound traffic is denied by default. Declare the destination, then grant it to one module. This is the [console example](../../examples/outbound/aiv.toml).

```toml
[modules.gateway]
exports = ["charge", "lookup"]
grants = ["Http<payments>"]

[outbound.payments]
host = "pay.example.com"
timeout_ms = 2000
max_bytes = 4096
secret_env = "PAYMENTS_TOKEN"

[outbound.payments.calls.charge]
method = "POST"
path = "/v1/charges"
headers = { idempotency-key = "key" }
inputs = ["key:String", "order:String", "amount:Int", "currency:String"]
reply = ["id:String", "status:String"]
```

- **Request template.** An input named in `{braces}` fills one path segment or query value and is percent-encoded. An input named in `headers` fills that header. The rest form the JSON body in the declared order. Each input has exactly one place. `GET` and `DELETE` have no body.
- **Reply.** Only the declared `String`, `Int` and `Bool` fields reach the program. The host drops the others.
- **Limits.** `timeout_ms` covers name resolution, handshake, request and reply together. `max_bytes` bounds the reply body. Both are required. `port` defaults to 443.

The program calls a function with an ordinary signature. It has no function that accepts a host, a method or a header name.

```aivl
charge key order amount currency!Http<payments> = case payments.charge(key,order,amount,currency)
  Ok(payments.ChargeReply(id, status)) -> f"$id $status"
  Error(failure) -> explain(failure)
```

A declaration approves nothing by itself. The calling module needs the `Http<payments>` grant and every public operation on the path must declare the effect. Use `aivk inspect PROJECT --json` to review the approved table under `outbound`. Use `aivk teach --outbound` for a short card.

| Attempt | Result |
|---|---|
| Call without the grant | E301 at check time |
| Hide the effect from a public contract | E201 at check time |
| Use a template that the manifest does not declare | T001 at check time |
| Import, grant or declare an unknown destination | N102 at check time |
| Declare an invalid destination or name another secret | N101 at check time |
| Start without the named credential | N103 before the program starts |

## What the host checks

The [client](../../packages/outbound/client.hrl) runs in the trusted host. The compiler embeds one plan per approved call.

1. Build the request. An empty path value, a dot segment, a control character in a header or invalid UTF-8 stops here.
2. Resolve the name. Refuse the call if any answer is a loopback, private, link-local, metadata, multicast or other [special-purpose address](https://www.iana.org/assignments/iana-ipv4-special-registry/iana-ipv4-special-registry.xhtml). Connect to the address that was checked, without a second lookup.
3. Require TLS 1.2 or 1.3. Verify the chain, the validity dates and the host name.
4. Send once. The host never follows a redirect and never repeats a request, whatever its method.

A test destination sets `test_loopback = true`. It reaches loopback addresses and nothing else, so a test manifest cannot contact a real provider and a production manifest cannot be pointed at the local machine.

## Read a failure

The type separates calls that had no effect from calls that may have had one. The caller owns the request and gives the worker permission to send it. A failure before that permission cannot have changed anything remotely.

| Failure | Meaning | Was the request sent? |
|---|---|---|
| `Denied` | The host refused the input, the address or its own configuration | No |
| `Unreachable` | No verified connection before the deadline | No |
| `Tls` | The peer failed verification | No |
| `Timeout` | The deadline passed after sending | Perhaps |
| `Invalid` | The connection ended, or the reply was malformed or lacked a declared field | Perhaps |
| `TooLarge` | The reply exceeded `max_bytes` | Yes |
| `Status(Int)` | Any final status outside 2xx, including redirects | Yes |

[RFC 9110](https://www.rfc-editor.org/rfc/rfc9110.html#section-9.2.2) allows automatic retries only for idempotent requests. This client leaves every retry to the program.

## Keep the credential in the host

`secret_env` names an environment variable. The host reads it for each call and sends it as a bearer token. The compiler rejects names that start with `AIV_` or `ERL_`, toolchain variables and the storage key, so a manifest cannot send a database URL to a provider. The compiler never reads the value. Two artifacts built with different values have identical members.

A provider can echo the token. The host rejects a reply when a declared string contains it, including a JSON-escaped spelling. It cannot recognize a transformed copy, such as Base64. Treat an approved provider as trusted with its own credential.

An artifact started directly, without `aivk run`, returns `Denied` when its credential is missing or malformed.

By default the host trusts the system roots. Set `AIV_OUTBOUND_CA_FILE` to an absolute PEM path to trust only those roots.

## Settle an uncertain payment

The [payments example](../../examples/payments/aiv.toml) records each payment in the existing [encrypted ledger](storage.md). The entry votes on every revision like in any [typed transaction](operations.md). The `[payment]` table names four operations. The compiler checks their types and effects.

```toml
[payment]
charge = "gateway.charge"   # (String, Payment) -> Payment with an Http effect
lookup = "gateway.lookup"   # (String, Payment) -> Payment with an Http effect
event = "payment.event"     # (String, String, Payment) -> Payment, pure
review = "payment.review"   # (Int, Payment) -> Payment, pure
key_seconds = 86400
webhook_env = "PROVIDER_WEBHOOK_SECRET"
```

The record is the application's own type. It needs `stage` with a fieldless enum and `expires: Int`. The [decision](../../examples/payments/src/payment.aivl) and the [outcome mapping](../../examples/payments/src/gateway.aivl) stay in Aiv. The [host](../../packages/server/payment.hrl) only fixes the order of the steps.

1. Commit the intent as revision 1 and stamp its deadline.
2. Derive the idempotency key from the committed revision, with no transaction open. The key contains the payment ID and a SHA-256 digest of the namespace, ID and complete payload. Nothing can rewrite that revision, so the key stays the same after a restart or a storage key rotation.
3. Call the provider once. Only the process that committed revision 1 makes this call.
4. Commit what the program concluded. If another process settled the payment first, discard the conclusion.

| Stage | Reached when | Next |
|---|---|---|
| Pending | The intent is durable and no outcome is recorded | Any other stage |
| Unknown | The request may have arrived and no usable reply did | Confirmed, Failed or Review |
| Confirmed | The provider reports a paid charge for the same order, amount and currency | Final |
| Failed | The request was never sent, was declined with 402 or failed at the provider | Final |
| Review | The key expired without an answer | Confirmed or Failed |

A host that dies between steps 1 and 4 leaves a Pending payment. It is open, exactly like an Unknown one. An open payment is only looked up. The host never charges it again, not even when the provider reports no charge.

```sh
aivk deploy examples/payments --postgres pay
aivk pay submit examples/payments --postgres pay < intents.jsonl
aivk pay reconcile examples/payments --postgres pay
aivk pay events examples/payments --postgres pay < events.jsonl
aivk pay status examples/payments --postgres pay
```

`submit` reads one intent per line, such as `{"key":"p1","value":{"stage":"Pending","order":"order-1","amount":1200,"currency":"EUR","reference":""}}`. The same intent again returns the recorded stage as `replay`. Another payload for the same ID returns `conflict`. `reconcile` looks up every open payment with the provider's credential and moves it to Review after its deadline. `status` lists stages without calling the provider. Each step receives only the credential that it uses.

### Apply a provider event

`events` reads `{"signature":"t=TIME,v1=HEX","body":"..."}` lines. The signature is HMAC-SHA256 over the time, a dot and the exact body. The host accepts five minutes of difference. The body holds `id`, `key`, `status` and `reference` as strings. The complete idempotency key must match the stored payment.

A repeated event ID returns `duplicate`. An event that arrives after a final outcome returns `reject` and changes nothing. Watch for `reject` lines, because a provider that contradicts a final outcome needs a person.

A project with `[payment]` has no listener and no raw ledger command. `serve` and `bundle` refuse it. A client could otherwise record an outcome without asking the provider.

## Reproduce the checks

```sh
cargo test --locked --offline -p aivlang --test outbound --test payment
just outbound-check
just payment-check
```

- **[Offline approval](../../tools/cli/tests/outbound.rs).** Denials at check time, the address ranges with their immediate neighbors, header and path injection, and the absence of the credential from ten Kit commands.
- **[Local TLS provider](../../tools/cli/tests/outbound_tls.rs).** `just outbound-check` starts an [Erlang provider](../../tools/cli/tests/outbound_tls/double.escript) with disposable certificates. It covers 46 calls: wrong name, expired and unknown issuer, plain TCP, a silent peer, redirects, slow and oversized replies, ambiguous framing and a reflected credential. Each write arrives once. No refused destination receives a connection.
- **[Offline decision](../../tools/cli/tests/payment.rs).** An [independent Aiv oracle](../../tools/cli/tests/payment/oracle.aivl) checks all 25 stage pairs and every failure. It detects eleven planted defects.
- **[Live trial](../../tools/cli/tests/payment_postgres.rs).** `just payment-check` uses a disposable PostgreSQL 19. It drops replies after a charge, kills the host while the provider holds the reply, races four hosts, repeats and reorders events and lets a key expire. The provider records one attempt and at most one charge per payment.

One failed attempt is worth keeping. The first observer registered two test names for one address in separate calls. The second call replaced the first name, and some of 40 concurrent calls failed as `Unreachable`. The client was correct. The provider's connection count made the missing calls visible.

## Limits

- The client supports IPv4, HTTP/1.1, JSON bodies and bearer tokens. It has no proxy, client certificate, certificate revocation check, connection reuse or rate limit.
- Outbound calls run from a console entry or from the operations in `[payment]`. A `[web]` or `[access]` service cannot use them yet.
- An operator runs `aivk pay` over standard input. There is no HTTP route for webhooks, no schedule for `reconcile` and no authorization per user. Review is a recorded stage. Nobody is notified.
- The event format is fixed. Adapt a real provider's events before passing them on, after verifying the provider's own signature.
- A crash before the request leaves a payment that was never charged. It reaches Review instead of being sent later.
- `key_seconds` is the operator's statement about the provider. The host cannot verify it.
- `reconcile` and `status` open the whole history on each pass.
- The [combined trial](roadmap.md#parallel-service-research), with a project move and a payment intent in one transaction, was not attempted.
