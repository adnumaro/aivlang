# Outbound calls and unknown outcomes

> **Frozen at 0.3.0-dev.15.** This chapter describes that version and gets no more changes, except that its examples use the current syntax. Only the table [What is beyond each number](#what-is-beyond-each-number) stays current, because a test compares it with the code. For the current version read [Calling an outside service](../guide/pages/outside-services.md) and [Delivery and recovery](../guide/pages/delivery-and-recovery.md).

An external service can time out, answer with an unexpected body or fail with a status that nobody foresaw. The request may still have worked. Aiv gives that situation a type. Every outbound call returns one of four outcomes, and the compiler accepts it only where `Unknown` stays visible.

This work covers two items of the [parallel service research](roadmap.md#parallel-service-research). Every trial uses synthetic data and a local provider. No real provider was contacted.

## Approve a destination

Outbound traffic is denied by default. Declare the destination, then grant it to one module. This table is like the one of the [console example](../../examples/outbound/aiv.toml).

```toml
[modules.orders]
exports = ["place", "find"]
grants = ["Http<shop>"]

[outbound.shop]
host = "localhost"
port = 8443
test_loopback = true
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

**A table reaches a test server on the same machine and no real service.** Nobody can sign a table, so the host connects only if it has `test_loopback = true`, and only where no trusted keys are set up. The host sends the made-up credential `aiv-test-credential` and does not read the variable that `secret_env` names. `aivk check` says so. For any other address `aivk run`, `aivk build`, `aivk bundle` and a pass of `aivk dispatch` stop with the error code U011. Describe a real service in a [contract](contracts.md), which somebody else signs. The rest of this page holds for both, except where it speaks of a real credential: only a signed contract gets one.

## Declare what you expect

The operator describes the answers that the product understands. Everything else arrives as `Unknown`.

| Declaration | Meaning |
|---|---|
| `Status = ["accepted", "shipped"]` | A closed set. The program receives constructors such as `Accepted`. Write `shop.Accepted` only if another module declares the same name. Another text makes the reply unknown. |
| `Order = ["id:String", ...]` | A record. Fields use `String`, `Int`, `Bool`, `List(T)` and other declared types. |
| `"order:String@metadata.order"` | A field at another place in the body. It also places an input there. |
| `"code:String?@error.code"` | An optional field. It arrives as `Result(String, Nil)`. JSON null and an absent key mean the same thing. |
| `accept = [200]` | Statuses that carry the reply. 200 is the default. |
| `refuse = [402]` | Statuses that carry the record named by `error`. |
| `keep = ["request-id"]` | Response headers that accompany every outcome with a response. |
| `fixed = { api-version = "2026-11-01" }` | Request headers with a constant value. |
| `body = "form"` | Form encoding for request bodies. `metadata.order` becomes `metadata[order]`. JSON is the default. |

Each input has exactly one place: a segment or query value in the path, a header or the body. The fixed text of a path follows [the same rule as in a contract](contracts.md#fill-in-the-form). The compiler rejects unresolved types, cycles, repeated constructors and two inputs for one place with N101.

## Read the outcome

```aivl
describe result = case result
  Answered(reply: Order(id, ..), ..) -> f"order $id"
  Refused(refusal: Problem(code), ..) -> f"refused $code"
  Unsent(_) -> "not sent"
  Unknown(..) -> "unknown"
```

| Outcome | The host saw | Did the request leave? |
|---|---|---|
| `Answered(reply, kept)` | An accepted status and a body that matches the declaration | Yes |
| `Refused(status, refusal, kept)` | A declared refusal status and a body that matches `error` | Yes |
| `Unsent(reason)` | `Denied`, `Unreachable` or `Tls` before the first byte of the request | No |
| `Unknown(cause, kept)` | Anything else after sending could start | Perhaps |

The cause is `Timeout`, `Interrupted`, `TooLarge`, `Unexpected` or `Status(Int)`. A queue adds `RecordFull`, see [a list longer than a record](#follow-an-answer-to-its-end). A declined card is `Refused` with its code. A broken service is `Unknown` with status 503. A 402 page from a proxy is `Unknown` too, because its body is not the declared error.

Only the host can decide the row. It knows whether application bytes left. The worker that holds the connection asks its caller for permission after it verified the peer, and a failure before that permission is `Unsent`. Read a kept header with `outbound.header(kept, "request-id")`.

## Unknown needs its own row

Gleam already requires every constructor or a wildcard. The wildcard is the problem. It lets an author write "everything else is a failure", and a timeout recorded as a failed payment is how a customer pays twice.

```text
T005 · This row also matches Unknown. Add the row Unknown(..) before it and decide
what an unanswered request means.
```

An outcome has three uses. The compiler rejects every other one with T005.

1. A `case` matches it and has a row for `Unknown`.
2. A call passes it to a parameter of the type `Outcome(reply, refusal)`.
3. A function returns it.

A row above can give it a name first. The name must then reach one of the three uses **on every path**. This function is rejected, because the first row answers without looking.

```aivl
rush!Http<shop> key units =
  r = shop.place(key, "s", units)
  units > 5 -> "failed"
  _ -> describe(r)
```

The rule needs no list of forbidden tricks. A guard such as `_ if r == ...`, a comparison, a tuple whose other field is read later, a list, a `Result`, a declared type that stores the outcome, a generic helper, an ignored parameter and a discarded call are all outside the three uses. A wildcard is valid only after a complete `Unknown(..)` row without a guard. It then covers the remaining outcomes.

**Limit of the guarantee.** The compiler makes the author decide. It cannot judge the decision. This row of the [payments adapter](../../examples/payments/src/adapter.aivl) compiles and is wrong. It names the module because the domain has an `Unknown` stage too.

```aivl
outbound.Unknown(..) -> failed(p,"assumed")
```

An independent test catches it. The [oracle](../../tools/cli/tests/delivery/oracle.aivl) reports `doubt` for this change. The queue described below also records what the host saw, whatever the program concluded.

## What the host checks

The [client](../../packages/outbound/client.hrl) runs in the trusted host. The compiler embeds one plan per approved call.

1. Build the request. An empty path value, a dot segment, a control character in a header or invalid UTF-8 stops here.
2. Resolve the name. Refuse the call if any answer is a loopback, private, link-local, metadata, multicast or other [special-purpose address](https://www.iana.org/assignments/iana-ipv4-special-registry/iana-ipv4-special-registry.xhtml). Connect to the address that was checked, without a second lookup.
3. Require TLS 1.2 or 1.3. Verify the chain, the validity dates and the host name.
4. Send once. The host never follows a redirect and never repeats a request, whatever its method.

`timeout_ms` covers all steps together. `max_bytes` bounds the reply. A test destination sets `test_loopback = true` with `host = "localhost"`, and the Kit refuses one of them without the other. It reaches a loopback address and nothing else. So a declaration for tests cannot contact a real provider, and one for a real provider cannot be pointed at the local machine.

`secret_env` names an environment variable. For a signed contract the host sends its value as a bearer token. It reads the value once, before a module of the program is loaded or called, keeps it in a process of its own and removes the variable. Later calls in the same process authenticate from the kept value. The compiler never reads the value and rejects names that start with `AIV_`, `ERL_`, `LD_` or `DYLD_`, toolchain variables and the storage key. Two artifacts built with different values have identical members. By default it trusts the system roots. Set `AIV_OUTBOUND_CA_FILE` to an absolute PEM path to trust only those roots.

**The filter on replies searches the raw text for the credential.** It looks for the exact value, and for the value as escapes can spell it: every `\uXXXX`, in capitals or not, counts as its character, and every other backslash as nothing. That needs no decoder, so a repeated key, a second value on the next line or a cut-off body hides nothing. A declared text or number that contains the credential makes the outcome `Unknown`. A kept header with it is dropped, like an undeclared field and the body of an undeclared status. A copy that the provider changed in another way is not recognised: Base64, percent-encoding, capitals, a part of the value, or the value split over two fields. A number changes by itself. `000907712340` comes back as `907712340`, and `-90210771234` without its sign is another number. Such a copy in a declared field reaches the program, and the ledger keeps it encrypted if the program does. Use a credential that is not a number, and do not declare fields in which a service repeats the request.

## Compare the declaration with recorded replies

The compiler checks the form of a declaration. Whether the provider agrees is a fact about somebody else's service. Declare `"state:Status"` where the provider sends `status`, and `aivk check` still prints OK. The first real reply is then `Unknown(Unexpected)`, after the request had its effect. For a payment the charge may exist and the program cannot tell.

Keep a few recorded replies per call in `samples/DESTINATION.toml`, next to the manifest. State for each one the outcome that the product expects. An operator [approves the file](#keep-the-evidence) in `[outbound.DESTINATION]`. This is part of the [console example](../../examples/outbound/samples/shop.toml).

```toml
[place.accepted]
expect = "Answered"
status = 200
headers = { request-id = "req-1001" }
body = '{"id":"ord-1001","status":"accepted","units":2,"warehouse":"north"}'

[place.duplicate]
expect = "Refused"
status = 409
body = '{"code":"duplicate"}'

# The product does not understand this status. It must stay Unknown.
[place.backordered]
expect = "Unknown"
status = 200
body = '{"id":"ord-1002","status":"backordered","units":2}'
```

`aivk check` decodes every sample and fails with N104 when one lands on another outcome. [Every other command that reads the project](#one-verdict-for-every-command) refuses the same tree. No artifact comes from a tree whose samples fail, and no request leaves it. With the wrong declaration above:

```text
N104 · samples/shop.toml · find.shipped · expected Answered, the host decodes
Unknown(Unexpected). The declaration reads "state" and the sample has no value
there. Keys that the declaration does not read: "status".
samples/shop.toml · place.accepted · expected Answered, the host decodes
Unknown(Unexpected). The declaration reads "state" and the sample has no value
there. Keys that the declaration does not read: "status", "warehouse".
  A sample is a recording. Correct the declaration and keep the sample. See
  aivk teach --error N104.
```

Write `status` again and the same samples pass.

```text
OK · 2 modules · 4 functions · types, architecture, and effects · 5 outbound samples
```

The message names the file, the call, the sample, both outcomes and the first place where the body and the declaration disagree. One run reports every failing sample.

| The message ends with | The sample has |
|---|---|
| `"units" is declared Int and the sample has a text.` | Another JSON type |
| `"status" is declared one of "accepted", "shipped" and the sample has another text.` | A text outside the closed set |
| `The declaration reads "metadata.order" and the sample has no value there. Other keys there: "delivery".` | No value at a nested place |
| `"data[1].status" is declared one of "succeeded", "failed" and the sample has another text.` | A wrong item in a list |
| `Status 201 is in neither accept nor refuse.` | An undeclared status |
| `The body has 4135 bytes and max_bytes is 4096.` | A body over the limit |
| `content-length states more than max_bytes, which is 4096.` | A trimmed body under the provider's own length |
| `The body is not one JSON value with distinct keys.` | Text, HTML or a repeated key |

**A refusal never holds a value from the file.** It names the field and says that both sides differ, because a recorded text can be personal data and a refusal goes to logs and to authors. A key is named only if a declaration could name it. Any other key, such as an e-mail address, is counted, `2 that a declaration cannot name`, or shown as `…` in a place. `aivk inspect --samples` shows the values, also those of a sample that fails.

**An expected `Unknown` is a decision too.** The `backordered` sample passes because the product does not understand that status. Add `"backordered"` to `Status` and the same sample fails with `expected Unknown, the host decodes Answered`. Somebody then decides what a backordered order means, and an operator approves the new `expect`. [examples/payments](../../examples/payments/samples/gateway.toml) keeps a `processing` charge and a 402 page from a proxy as `Unknown` in the same way.

### One decoder

A second decoder in the Kit would drift from the host's. The check has none. It compiles the generated `aiv_outbound` module, the same source that `aivk build` packages with the same plans. It writes each sample as the bytes of an HTTP response and enters the [client](../../packages/outbound/client.hrl) at `out_answer`, where a live call enters after its request was permitted. The status line, the budget of 64 header lines, the framing, the size rule and the body are then read by the code that reads a live reply.

One part is a stand-in. The client reads from OTP's `ssl`, and a recording has no connection. A [module of 42 lines](../../runtime/beam/samples_socket.erl) serves the recorded bytes in its place, cut by the packet decoder that `ssl` uses. The [loopback suite](../../tools/cli/tests/outbound_tls.rs) guards it: 20 replies of the local TLS provider, written down as samples, must land on the outcome and the cause that the same replies had over TLS.

The [runner](../../runtime/beam/samples.escript) also explains a refusal. It compares the framing headers with the body, then asks the decoder's own `out_field` and `out_at` about each declared field and names the first one that they refuse. It can name a place. It cannot change an outcome.

**Write the reply as the provider sent it.** Keep `content-length` and `transfer-encoding` if you copy headers, because the check believes them. A body that was trimmed or formatted after the recording no longer matches its `content-length`, and the sample fails. Leave the header out and the body ends with the connection. A body with `transfer-encoding = "chunked"` is written without its chunk sizes and is read as one chunk. A `content-encoding` other than `identity` is refused, because the host reads no compressed reply and the text in the sample is not what was sent.

[S1](escapes.md#thirteen-more-in-the-comparison-with-recorded-replies) records what a check that measures the body itself lets pass: a sample that states 2,000,000 bytes, 80 header lines or two framings.

### State the request too

A sample may also state the request that the provider's documentation shows for given inputs.

```toml
[place.accepted.request]
inputs = { key = "k-1001", sku = "sku-7", units = 2 }
method = "POST"
path = "/v1/orders"
headers = { idempotency-key = "k-1001", content-type = "application/json" }
body = '{"sku":"sku-7","units":2}'
```

The host's `out_request` builds the request from `inputs`. The check compares the method, the path, each stated header and the whole stated body with it. A part that the sample leaves out is not compared, and the host may send more headers than the sample states. A request with `inputs` alone would compare nothing, so it is refused. A stated body is the whole body. Both bodies are read in the declared encoding first, so key order, spacing and form escaping do not matter. Then they must be equal, key by key: `item.sku` is not `sku` inside `item`, `null` is not an absent key, and `body = ""` says that the request has none. Place `sku` at `item` in the manifest and the project still compiles, but:

```text
N104 · samples/shop.toml · place.accepted · request · Body field "item": the host
sends it and the sample states nothing there.
```

Nothing else reports a missing or misplaced input before the real provider refuses the request. `inputs` gives every declared input with its declared type, and a closed set as its text. A sample never holds a credential. The check refuses `authorization`, `proxy-authorization`, `cookie` and `set-cookie` headers, never reads `secret_env` and builds the request without a bearer token.

### Keep the evidence

A failing sample is evidence against the declaration. Removing it must not be the cheapest way to pass, so the manifest states which file was approved:

```toml
[outbound.shop]
samples = { replies = 5, sha256 = "0b17272f842dc9c5d5eb5b47bb3fb01082b805a02850f8d48abd11c846d91638" }
```

| Change | `aivk check` |
|---|---|
| Edit, comment out or empty the file, or change an `expect` | N104, `[outbound.shop] does not state this file` |
| Remove the file or the directory | N104, `this file is missing` |
| Put a file in the place of the directory | N104, `Keep recorded replies in a directory` |
| Add a file that the manifest does not state | N104, `[outbound.shop] does not state this file` |
| Approve a file without a sample, or a table without one | N104, `Record at least one reply` |
| Remove the last sample of a declared answer and approve that | OK, and the line ends with `no recorded reply for shop.place 409` |

No refusal prints the line that would clear it. An operator asks for that line with a separate command, which first shows what it covers. This is the end of the listing of a file that lost one sample:

```text
$ aivk inspect examples/outbound --samples
samples/shop.toml · recorded replies: 4
  place.accepted · Answered
    HTTP 200
    header request-id = "req-1001"
    id = "ord-1001"
    status = "accepted"
    units = 2
    warehouse = "north" · not read
    request input key = "k-1001"
    …
  place.backordered · Unknown(Unexpected) · "status" is declared one of
      … "accepted", "shipped" and the sample has another text.
    …
  find 200 · no recorded reply
aiv.toml states another file, recorded replies: 5
An operator who has read every value above states this file in
[outbound.shop]:
samples = { replies = 4, sha256 = "46c76e27…" }
```

The listing holds every value of every reply with its place, whether or not the declaration reads it, and the request that the sample states. Beside a stated part that differs it shows what the host sends. It is the one place that shows recorded values, because nobody can approve what they cannot see, so it can hold personal data. A sample that fails is listed too, without the line for the manifest. A manifest that states only a digest, the form of an earlier Kit, is refused with a message that says so, and this command still works on it.

`replies` repeats the count so that a change from 5 to 4 also shows to whoever reads the manifest. The check refuses a count that the file does not have.

**Two files that say something different have different listings.** A [test](../../tools/cli/tests/outbound_samples.rs) changes each word and each number of the example's samples in turn and requires another listing or a refusal. Comments, the order of keys, spacing and two spellings of one value, such as `1e2` and `1.0e2`, are not told apart. The digest covers them, and only spacing can matter, through `max_bytes`, which shows as another outcome. The listing helps a person to see a difference in these ways:

- Only printable ASCII appears as itself. Every other character is written as `\uXXXX`, so an invisible letter or a letter of another alphabet cannot pass for a known one.
- A number keeps its digits. `1.00000000000000000001` does not become `1.0`. OTP's decoder changes two spellings before the Kit sees them: `-0` is listed as `0`, and `1e2` as `1.0e2`.
- More than four blanks in a row appear as a count, `\{150 spaces}`.
- No line is wider than 78 columns. A longer one goes on after `…`, and each piece of a text has its own quotes.

**The file cannot draw its own listing or its own refusal.** What came from a file, an argument, a provider or another program and what somebody reads are two types in [show.rs](../../compiler/transition/src/show.rs). An output takes the second. It is made of literals, numbers and foreign text, and foreign text has one conversion, which quotes and escapes it. A plain string does not compile there. The [runner](../../runtime/beam/samples.escript) renders nothing: it marks what it read, and the Kit converts it. A test puts a line break and a forged row at 30 places of a sample file and at its name, and reads every line and every JSON string of five commands.

The compiler's own explanations keep their lines, because they hold names and types. What a TOML parser or a tool such as `erlc` says can repeat what it read, so each further line of it starts with `|`.

**What guards the exit, and what does not.** The type guards the listing and the refusals of the comparison. The rest is weaker:

- **Other refusals can repeat a text without quotes.** About 200 diagnostics are put together as a string, for example from an entry point or a grant in `aiv.toml`. Such a message is one line, its unknown characters are escaped and a gap of more than four blanks is a count. Inside that line the text can still read like words of the Kit. That is [open as P3](escapes.md#three-more-in-what-the-kit-prints).
- **Only a terminal gets folded lines.** There the Kit ends each line of a refusal at 78 columns and starts the rest with `…`, so no text of a file begins a line. A narrower terminal breaks it again. Through a pipe each line stays whole, and the program that shows it decides where to break. There a text padded with visible characters can still begin a line.
- **A search guards against other ways out.** A [test](../../compiler/transition/src/show.rs) reads the Rust sources of both compilers, the backends, the runtime and the packages. It fails for a print macro, a use of `stdout` or `stderr`, a path such as `/dev/stdout`, `leak`, a new call of `show::exact` and a panic that names a text without escaping it. It finds these spellings on one line and nothing else. It does not see a macro or function of another crate, a call into C, or a literal made of a text in another way. It leaves out panics in the compiler inherited from Gleam.
- **Three outputs follow other rules.** JSON reports escape it and are not folded. A task card holds source with its own lines. `aivk fill --emit` and `aivc cpp` print a source file byte for byte.
- **The program's own output passes through.** `aivk run`, `aivk single` and `aivk serve` do not touch what the application prints. Whoever reads it reads the application and not the Kit.

The approval does not stop an agent that may edit the manifest. It moves the removal into the file that an operator approves, together with the destination and the grants, and it makes the honest repair the shorter one: correcting the declaration is one edit, and hiding the sample is two. A project that never recorded a reply still passes, and the report names what nothing has shown.

A new recording therefore changes the bytes of `aiv.toml`, and with them the project identity in a bundle. The queue is not bound to it, so no new queue is needed.

### A field that no reply fills

An optional field with a wrong path passes every sample, because the host reads it as absent. Write `"code:String?@error.kode"` where the provider sends `error.code`, and the program sees a refusal without a code forever. So a declared field needs one accepted sample that fills it:

```text
N104 · samples/gateway.toml · ApiError · No recorded reply has a value at
"error.kode". Keys there that the declaration does not read: "code". Correct the
path, record a reply that has it or remove the field.
```

The rule covers each record type that an accepted sample decodes into, across the calls of a destination. A field that is `null` in every sample counts as absent. A list that is always empty says nothing about its items, so it needs one sample with an item, unless another sample shows the item's type.

It is a refusal and not a remark, because `?` would otherwise be the cheapest way past N104. The cost falls on a field that the provider sends rarely. Leave it out until a reply has it: a key that the declaration does not read does no harm. A text of a closed set that never appeared is not refused. A wrong one there leaves the real value `Unknown`, which is safe.

### An answer that nobody recorded

The declaration states each answer as a call and a status. `aivk check` names every one that no sample exercised, and so do `aivk check --json` and `aivk evidence` in `answers_without_samples`:

```text
OK · 2 modules · … · 4 outbound samples · no recorded reply for shop.place 409
```

Here the four samples pass, and nothing has ever read the declared error type. That is not refused. A provider's refusal can be hard to provoke, and an unread declaration leaves the real reply `Unknown`, which is safe. But the report must not look the same as one where every answer was seen.

An expected `Unknown` passes for any cause. `aivk check --json` gives the cause of each one in `unknown_samples`, such as `Unknown(Status(503))`.

### Where it lives

The comparison is part of `aivk check`. It has no command of its own, for three reasons.

- An author already runs `aivk check` after every edit. A second command would be one more step that nobody verifies.
- The replies stay out of `aiv.toml`, which holds only their digest. An author reads the manifest for every task, and one reply can be as large as `max_bytes`.
- A project without `samples/` starts no BEAM and checks as before. With samples, one `aivk check` of the payments example took 0.39 to 0.57 seconds instead of 0.02, with a debug Kit and OTP 29 on one Mac. That is one BEAM start and one compilation of the host module. Reading each sample as bytes added about 0.1 seconds in the quietest of eight alternating pairs, 0.48 against 0.58 seconds. The machine was busy, and the other pairs vary too much to use.

### Limits of the comparison

A sample file can hold any reply, also one that the host would refuse, so `max_bytes` does not bound it. The comparison has limits of its own. Past one of them the answer is N104, and no partial result is used.

| What | Limit | The refusal names |
|---|---|---|
| A file of `samples/` | 64 MiB | The file |
| The process that reads one reply | 256 MB of heap | The reply |
| The process that waits for it, with what it keeps of all replies | 256 MB of heap | `samples` |
| All values that `aivk inspect --samples` lists | 128 MB of text | The reply that passes it |
| All replies of a project | 2 minutes on the clock | `samples` |

These are limits of a heap and not of the machine's memory. The script and the Kit together reached 480 MB on 60 replies of 1 MiB, nearly a full file, and 524 MB for a long listing.

**If the refusal names a reply, record a smaller one, such as a shorter page of a list. If it names `samples`, record fewer or smaller ones.** Then no single reply has to be too large. The check keeps each key that no field reads, next to a field that no reply has. So 15 replies of 809 KB with objects keyed by id are too much together, beside one optional field that none of them has.

**`aivk check` compares most replies of 1 MiB, the largest that a destination allows, and not all.** The [tests](../../tools/cli/tests/outbound_samples.rs) have 500,000 lists in each other, 140,000 objects in each other, 350,000 declared records with one optional field and 524,000 numbers. A list of 349,521 empty objects, each declared with 30 optional fields, is refused.

**`aivk inspect --samples` needs more, because it has a line for each optional field that a record lacks.** These are rows like `{"id":7}`, of which only the first has every field:

| Optional fields of a row | Listed up to | Refused from | `aivk check` at 1 MiB |
|---|---|---|---|
| 8 | 736 KB, 58,819 rows | 768 KB | Compared |
| 30 | 256 KB, 20,984 rows | 288 KB | Compared |
| 60 | 96 KB, 8,209 rows | 128 KB | Compared |

Nesting has the same effect, because each value stands there with its whole path. If each level holds a value beside the next level, the listing fits up to about 8,000 levels, which is 32 KB of lists. An operator approves what they have read, so a reply that cannot be listed cannot be approved. Record a smaller page.

**The two minutes are time on the clock.** So a busy machine can refuse an honest project. 100 replies of 1 MiB took 6 to 15 seconds on a quiet machine with ten cores and 83 to 135 seconds beside 100 busy processes. 140 replies were refused there, at a load of 254, and took 33 seconds without them. One file holds 63 of them, so 140 take three destinations. Run the command again when the machine is less busy. The examples took 12 seconds at a load of 50.

- **A file is refused by its size, before the Kit reads it.** 64 MiB hold ten replies of 1 MiB if every byte of them is escaped, which takes six for one, and 63 replies of plain text.
- **Nothing limits the memory of the Kit's own reading.** The limit holds for one file, and the Kit reads every file of `samples/` before the script starts. 60 files at the limit took 3,578 MB. The TOML parser needs up to about 79 times the size of a file: 8 MiB of short numbers took 632 MB, and 64 MiB took more than 4 GB. A file that grows between the check of its size and the read is read whole. It is open as [S19](escapes.md#thirteen-more-in-the-comparison-with-recorded-replies). Look at the size of a recording before you check a project that you did not write.
- **The script ends with the Kit**, also after `kill -9`. It holds a pipe that closes when the Kit is gone.
- **The Kit writes a copy of the replies to a temporary folder**, which only its user can open, and removes it. If somebody kills the Kit, the script removes it. The folder stays if both end at once, as after Ctrl-C or a closed terminal and sometimes after SIGTERM to both. It also stays if the Kit is killed before the script runs or after it has ended.
- `samples/` holds regular files, or links to them. A pipe, a device or a dangling link is refused.

### One verdict for every command

Every command that judges, builds or sends from a project refuses a tree whose samples fail, `aivk repair`, `aivk evidence` and `aivk deploy` included. The table names the few that go on. [S4](escapes.md#thirteen-more-in-the-comparison-with-recorded-replies) records what happens when each command checks for itself.

There is one definition of a checked project, `check_config` in [project.rs](../../tools/cli/src/project.rs): types, architecture and effects, then `infra/`, then the recorded replies. It takes what lies beside the manifest and `src/` as a parameter, so a caller that leaves it out does not compile. A new check goes in that function and every command has it.

| Commands | With a tree that `aivk check` refuses |
|---|---|
| `check`, `repair`, `evidence`, `inspect`, `context`, `describe`, `discover`, `teach OPERATION`, `focus`, `fill`, `ticket`, `compose`, `impact`, `protocol`, `witness`, `check-rule`, `check-targets`, `decide --from` | Refuse it. `impact` says only that the project does not check |
| `generate`, `prepare`, `build`, `bundle`, `run`, `serve`, `dev`, `deploy`, `grants`, `migrate`, `rebalance`, `placement`, `provision`, `repartition`, `dispatch` | Refuse it before they write, start or connect |
| `audit`, `grants --disable`, `dispatch` with `--status`, `--stage-only`, `--install` or `--cancel` | Go on. An operator looks at, prepares or stops what is deployed. They send nothing and do not judge the tree |
| `inspect --samples` | Refuses samples that fail and goes on with samples that nobody approved, because it is how an operator approves them |
| `advise`, `derive`, `reading`, `single`, `new`, `check-gleam` | Read no Aiv project that declares calls |

A [test](../../tools/cli/tests/verdicts.rs) runs each row on a tree with one failing sample, and on the same tree with the sample corrected. It compares its rows with `aivk help`, so a new command fails the suite until somebody decides where it belongs. The JavaScript client is checked on its own path and has its own test. `check-targets` exists only in a Kit with the native backend, and the offline suite does not build one.

**What holds the gate.** A command gets a checked project from `check_config`, `check` or `check_client` in `project.rs`, and all three compare the samples. So an option of a command cannot go round the comparison by itself. Two things are held by a table and not by the code:

- `check_without_samples` gives a project without the comparison. It has one caller, for four commands: `audit`, `grants`, `inspect` and `dispatch`. A new option of one of them could take that way. The test lists the options of the four and fails for one that it does not know.
- A command that prints a verdict without asking for a checked project is outside the gate. The rows find a new command. They do not find a new option of an old one that reads only the sources.

**One verdict does not mean no help.** `aivk repair` judges an edit by the error that it removes and by what it adds. No edit of a source changes what the samples show, so a failing sample is listed beside the other errors and in `remaining`, and the edit is still offered.

The price is the comparison in each of these commands, about half a second for a project with samples. A command that checks many candidates of one project compares once.

**Nothing is sent from a tree whose samples fail.** An operator can edit the manifest and start `aivk dispatch` without `aivk check`. The pass stops with N104 before it reads a credential or reaches the database. The commit stays pending and the provider sees nothing.

A [live test](../../tools/cli/tests/delivery_postgres.rs) records the proxy page as `Refused`. The pass is refused, the provider counts no attempt and the record stays `Pending`. With the example's own samples the same commit is then sent once, through the same queue.

A refused pass also runs no lookup and escalates nothing. While a sample fails, an `unknown` delivery stays `unknown`, also past its deadline. That order is intended, because a lookup decodes its reply with the same declaration. The pass exits with 1 and names the sample, so whoever started it sees why. One failing sample stops every delivery of the project, also those of another call or destination. An operator who records a reply that the product does not understand yet states `expect = "Unknown"`, which is true, and deliveries go on while the declaration is corrected.

An idle pass took 1.37 to 1.50 seconds without samples and 1.72 to 1.95 seconds with the seven samples of the payments example, in twelve alternating rounds on one Mac with OTP 29 and PostgreSQL 19. The pass with samples was 0.22 to 0.56 seconds slower in every round. An earlier run measured three passes of each kind in a row and showed 2.7 and 6.6 seconds for two passes with samples. That did not happen again and is unexplained. Run `cargo test -p aivlang --locked --offline --test delivery_postgres -- --ignored --exact sample_comparison_cost --nocapture` with a disposable database to repeat the measurement.

### What the samples cannot show

- **A provider that changes after the recording.** The sample keeps passing. Only a live `Unknown` shows the change.
- **Replies that nobody collected.** A declared answer without a sample passes, and the report names it.
- **Anything that no sample exercises.** A status that no sample has, the declared error of a call whose refusal nobody recorded and a text of a set that never appeared are not compared.
- **An invented sample, or an edit that an operator approved.** The check cannot tell a recording from a guess, and the digest only shows that the file is the approved one. A reply written by hand with an invented key satisfies an optional field with a wrong path. It proves nothing about the provider. The samples of both examples are synthetic.
- **Meaning.** A sample shows that `amount` is an integer. It does not show whether the provider counts cents.
- **The request, beyond what is stated.** The check compares with the documentation that the operator copied. It never sends the request, so a provider that refuses it is still found in production.
- **The transport.** Timeouts, certificates, a lost connection and the way a provider cuts its chunks are outside a sample. So are two headers of one name, an interim response before the answer, a body that is not UTF-8 and a reply that reflects the credential. The [local TLS provider](../../tools/cli/tests/outbound_tls.rs) covers those for the client, not for your provider.

### Admission questions for recorded samples

1. **Which problem does it prevent?** A declaration that is false about the provider compiles. The operator learns it from the first real reply, as `Unknown` after the request had its effect, and a customer may have paid for an order that the program cannot confirm. With `state` for `status` and no samples, `aivk check` prints OK today.
2. **What exactly does it prevent, and what remains?** A recorded reply that lands on another outcome than the one stated, and a stated request part that the host would send differently or not at all. The [tests](../../tools/cli/tests/outbound_samples.rs) reject 25 such replies and 15 such requests and accept the same samples with the matching declaration. Ten ways to edit or remove approved samples are refused. They also refuse five declared fields that no reply fills, and 39 command lines that read a failing tree. Everything in the list above remains. A declaration that is false in a way no sample exercises still passes.
3. **How will the AI know what to fix?** N104 names the file, the call, the sample, both outcomes and the first place that disagrees. Its hint and `aivk teach --error N104` say to keep the recording, change the declaration and leave the approval to an operator. A malformed sample file is reported with its line and without its contents.
4. **What is derived and what does product engineering decide?** The Kit derives the outcome of each sample and the request for its inputs, from the declaration and the host's client. The operator decides which replies to record and what the product expects for each. Whether a new status is `Answered` or stays `Unknown` is a product decision, and `expect` records it.
5. **Would a library or the Kit suffice?** The Kit suffices. The language does not change, and the manifest gains one key. A library cannot do it, because the decoder belongs to the trusted host and a test written in Aiv would need a second one. The alternative that exists today is a local TLS provider like the repository's own, 490 lines of test and a 265-line provider, against one file and one digest per destination.
6. **What does it cost?** One spelling and no new command. `aivk inspect` gains one option. An approval costs the reading of every recorded value, 38 lines for the five replies of the console example. The two example files have 42 and 56 lines. The Kit gained 676 lines of Rust, a 481-line runner, a 42-line stand-in for the connection and one function boundary in the client. The manifest gains one line per destination, with a count and 64 hexadecimal digits, and each new recording needs an approval. A check with samples starts one BEAM, about half a second, and a delivering pass takes 0.2 to 0.6 seconds longer, measured before samples were read as bytes. Source tokens of a sample were not counted, and no fresh author has tried the diagnostic, so repairs and total cost are not measured.
7. **Who verifies the outcome when something fails?** At check time the host's decoder gives the verdict. In production the same decoder gives `Unknown`, and the queue keeps it. With no samples nothing is compared, and the report names those calls. Collecting them stays with the operator.
8. **How will it evolve or be retired?** A new cause extends the report without changing a sample file. An imported provider description could generate the declaration, with samples as the independent check. Revisit the design if authors approve their own digests, if a call without samples should fail, or if 0.4 seconds per check matters enough to keep a BEAM alive. Retire it if providers publish contracts that the Kit can verify directly.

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

`aivk deploy` needs a [declaration of private terms](terms.md#declare-the-terms) on the command.

```sh
aivk deploy examples/payments --postgres pay
aivk dispatch examples/payments --postgres pay --install aiv_sender
aivk dispatch examples/payments --postgres pay
```

Nothing starts a pass by itself. The operator runs `aivk dispatch PROJECT --postgres NAME` whenever waiting work should leave, and again while the report shows work.

The dispatcher already gives each commit a ticket, a keyed digest of the exact committed request. It stays the same after a restart and after a storage key rotation. The manifest names the input that carries it with `key`. The host writes the ticket there after `request` returns, so the program cannot send another value or leave it out. `request` also receives the ticket and can place it elsewhere, such as in metadata for a later search.

| Queue state | Reached when | What happens next |
|---|---|---|
| `pending`, `active` | Nothing left the host | Claim it. Each pass tries a ticket once, three times at most. |
| `sending` | The peer is verified and bytes may leave from now on | Wait for the lease, which is the time limit of the slowest call and 40 seconds. A crash here ends in `unknown`. |
| `sent`, `refused` | The conclusion is in the ledger | Final |
| `unknown` | The outcome was `Unknown`, the ledger did not take the answer, or the sender died | Look it up. Never send it again. |
| `escalated` | The deadline passed, or the conclusion was refused or did not fit | A person decides, then closes it with `--cancel TICKET` |
| `cancelled` | A newer revision replaced the commit, the commit is older than the queue, or an operator closed it | Never sent again |
| `dead` | Three attempts ended before sending | The program receives `Unsent`, in the next pass if the last dispatcher died. The review lists it until a person closes it with `--cancel TICKET` |

The durable `sending` mark is the important step. The host writes it after it verified the peer and before the first byte. Without it a crash could not be told apart from a delivery that never started.

**One commit is one request.** The host protects that in four places.

- A conclusion that keeps the selected tag is refused and escalated, even if the entry would accept it. Its new revision would get a new ticket, and the provider would take it for a new request.
- Only the current revision of a record is sent. The host checks this again just before the first byte. An answer that comes later [settles only the decision that asked for it](#an-answer-belongs-to-its-decision). A notification that must go out even after the record moved on does not fit this mechanism.
- A new queue closes the commits that exist when it is installed. They receive new tickets, and a provider would take them for new requests. The report counts them as `skipped`. It does not begin while [one of them is open](#replace-a-queue).
- `request`, `settle` and the entry's vote run in [another process](#keep-the-program-away-from-the-credentials) with a limit on work, time and memory. An operation that never returns counts as no conclusion, and the delivery is escalated.

A client can still ask for a second request. If the entry lets it commit the selected tag again, that commit has its own ticket, also while an earlier delivery is `unknown`. Make the entry refuse that transition, as the example does.

A lookup must use GET. It settles a delivery only when its own outcome is `Answered` or `Refused` and the program concludes something new. `evidence --inbox` fails with Q503 while a delivery is escalated.

**The review has 32 places.** Each pass lists what a person has to look at, with its key, ticket and state. Answers of the provider come first, because money may have moved. Then come deliveries without an answer, and at the end the calls that never left. If there is more, the report says how much as `"more":14`. Every entry can be closed, and that makes room for the next one. So a person who runs a pass and closes what it shows sees 40 charges in two passes, however many dead calls an outage has left behind.

### What the queue promises

A decision is a commit in which a person asks for a call. What the queue writes about it belongs to it, and so do the next requests of a [sequence](#follow-an-answer-to-its-end). After the queue has noted that the outcome is unknown, people may edit the record and leave the tag alone, and it is still the same decision.

1. **One request.** In one queue a decision makes one request, or as many as `sequence` allows. Each one leaves the host once at most. Only a lookup is repeated. A new queue asks once more only if the operator says so with [`--include-history`](#replace-a-queue).
2. **Only while it holds.** A request leaves only for the decision that its record holds.
3. **Closed is closed.** After a person closes a delivery, nothing more leaves for that decision. No pass, installation, tag, key or flag opens it again. Somebody has to decide again in the record.
4. **Every answer arrives.** What the provider accepted ends on the record or in the review. There it stays until a person closes it, and then it does not come back. A person closes the answers that a review has shown, and no other. If the provider names two charges for one decision, the review shows both. If the database takes an answer nowhere, the pass fails and prints it.
5. **Its own answer.** An answer changes only a record that still holds the decision that asked for it.
6. **Nothing is forgotten.** An installation that would lose an open delivery changes nothing and names it. No install leaves behind a delivery that it could not read.
7. **Nothing is stuck.** A pass of a project that has a call for a waiting decision sends it. An installation is accepted when nothing is open and the former key is at hand. Whatever a review or an installation names, a person can close.

A test [makes up orders of events](#reproduce-the-checks) and checks all seven after every step. The [review record](escapes.md#the-credential-isolation) has the cases that led to them.

### An answer belongs to its decision

A person can take a decision back while its call is on the way, and decide again. The call cannot be recalled. Its answer closes its own ticket and nothing else.

The decision holds while the record is as the request left it. After the queue has noted that the outcome is unknown, people may still edit the record if they leave the tag alone. Then the answer settles the record as usual. In every other case the decision is over, and the ledger does not change.

| The late answer | What happens |
|---|---|
| Accepted | The delivery is `escalated`. Money may have moved for a decision that nobody holds any more |
| A declared refusal of the call | The delivery is `refused`. Nothing happened at the provider |
| None, or one that nobody can read | The delivery stays `unknown`. The lookup or the deadline ends it. The review shows the reply, if there was one |
| A lookup from which the program concludes nothing, also a refused one | It stays `unknown`. The provider may not see the charge yet |
| Accepted, after an operator closed the delivery | It returns to the review as `escalated`, unless a review has shown the same answer before. Nothing is sent. Close it again with the same ticket |
| Accepted, after a lookup or another host has settled the record | Nothing, if it is the same answer. If it is another one, the review shows both as `escalated`, and the record stays as it is |

The review then shows what the program would have written for its own decision, such as the number of the charge.

```json
{"key":"p1","state":"escalated","ticket":"4719…","answer":{"stage":"Confirmed","reference":"ch_good-1"}}
```

These are field values, and they leave in the report of the operator's pass. A value of more than 256 bytes stays out, and `"omitted":["reference"]` names it. The queue keeps the answer encrypted under a key that comes from the dispatch key.

**Two answers are the same when the review would show the person the same thing.** It shows the program's record when there is one, and the provider's reply when there is none.

- The record is the whole one that the program would write for its own decision, if the entry accepts it. It does not matter who brings it. A lookup can find a charge first, and the call that made the charge can answer later. That is one charge and one answer. If the two name different charges, the review shows both until a person closes them. That also holds when the record has taken the first one, whichever it was.
- Without such a record the reply counts as it came: its status and its whole body, up to `max_bytes`. Two replies that nobody can read may mean two things. The first may be an error page and the second a charge. A reply that was cut off equals no other.

```json
{"key":"p1","state":"escalated","ticket":"4719…","reply":{"status":200,"bytes":231,"body":"{\"id\":\"ch_7\",\"status\":\"on_hold\"…"}}
```

The queue keeps a keyed digest of each answer, whether a review has shown it, and whether a person has closed it. The review prints up to 1 KiB of a body. It leaves the body out if it is no text, or if it [contains the credential](#what-the-host-checks), also as escapes. Other content is the provider's, and it can be personal data. While a delivery is open the next pass asks again, so a lookup that nobody can read is kept only once the delivery is closed or its deadline has passed. A call has one reply and nobody looks up a closed delivery, so it can return as often as hosts still had a reply in hand, and no oftener.

An answer counts as shown once the pass has written its report. A pass that dies before that has shown nothing. If a person then closes the delivery, the answer still comes with the next review, and `--cancel` says so: `{"cancelled":true,"unseen":1}`.

**An answer in hand is not dropped in silence.** Between the reply and the ledger the answer is in the memory of the host alone. The database can say no at that moment.

| What refuses | What the host does |
|---|---|
| The ledger, for some seconds | Asks again after one, two and four seconds. The conclusion has an id, so it is written once |
| The ledger, for longer. An operator has disabled the grants, or the machine gives the program no time | The queue keeps the answer and what it was. The delivery is `unknown`, the review shows it, and the report counts a `worker_failure`. The next pass concludes from what was kept and asks nobody |
| The queue as well, or the whole database | Asks again for half a minute. Then the pass sends nothing more and stops with Q505. The message has the record, the ticket and the answer. That is the only copy |
| Nothing, but the queue was replaced under another dispatch key | Stores the answer, so that the review names the record, and prints it with Q505 |

```text
Q505 · An answer was received and not stored. The database refused it for half a minute, or the queue has another dispatch key by now.
"p1", ticket 4719…: "{\"answer\":{\"reference\":\"ch_good-1\",\"stage\":\"Confirmed\"}}"
```

Every answer is kept under the ticket that the provider knows, so it also arrives if the queue was replaced meanwhile. The host that brings it stops with Q502, and the review of the next queue shows it. If that queue has another dispatch key, its review names the record and the ticket, and shows `"answer":null`. So the host does not end with Q502 then. It prints the answer with Q505, because nobody else can read it. An installation with the former key takes over the answers of closed deliveries, and what was shown and closed of them. [Without it](#a-new-dispatch-key) nobody can check that, so the answers count as not shown. They are shown again as `null`, and nothing is sent again.

The new decision has its own ticket. The next pass sends it, whatever became of the old one.

In a service with `[access]` that holds for any id that the person gives it, because every revision names its author. Without `[access]` nobody is named. A commit that borrows the id of a conclusion then counts as the queue's own. If that delivery is closed, the new commit is cancelled and not sent. Use random ids.

### What is beyond each number

A limit that nobody crosses in a test is a guess about what happens there. These are the fixed numbers of the queue, what is beyond them, and what crosses them. A [test](../../tools/cli/tests/delivery.rs) compares this table with the numbers in the code. A new number fails it until it has a row, and a row has to name a test that exists.

| Number | Beyond it | Crossed by |
|---|---|---|
| 32 places in a review | `more` says how many are left out. Answers come first, and closing makes room | `review::dead_calls_do_not_hide_a_charge`, `review::more_charges_than_places_are_shown_in_turn`, and every made-up story above seed 4000, with two places |
| 32 deliveries in Q504, and in the report of `--unread-to-review` | The message counts all of them and ends with "and 8 more" | `review::whatever_an_installation_names_can_be_closed_for_good` |
| 3 attempts before sending | `dead`. The program gets `Unsent`, and nothing leaves any more | Every outage above |
| The lease: the slowest call and 40 seconds | Another pass calls the delivery `unknown` and looks it up. It is never sent again | `a_killed_dispatcher_never_sends_twice`, and the made-up stories |
| `deadline_seconds` | One last lookup, then `escalated` with what that lookup said. A machine that is too busy to build the request makes no lookup, and the delivery is `escalated` all the same | `review::the_last_lookup_before_the_deadline_is_kept` |
| `sequence` | `Unsent(Exhausted)`, and the program keeps what it has read | `sequence::an_endless_list_stops_at_the_approved_number` |
| `--limit`, 64 decisions in a pass | They wait. The report counts them as `backlog` and `pending` | `sequence::a_sequence_takes_one_place_in_the_limit_of_a_pass` |
| 5 seconds for each operation of the program, with the start of its process, tried twice | [Later and never wrong](#a-busy-machine). Before the request it costs no attempt. After the answer the queue keeps it for the next pass | `review::a_busy_machine_does_not_end_a_decision`, `review::a_clear_answer_is_concluded_by_a_later_pass` |
| 7 seconds of asking the ledger again, 31 seconds of asking the queue | The review, and then Q505 | `review::an_answer_in_hand_never_goes_in_silence` |
| 35 seconds for one conclusion in the ledger | The ledger has taken nothing, and the queue keeps the answer | `review::a_host_that_fails_while_it_concludes_keeps_the_answer` |
| 50 million steps of the virtual machine, 4 million words of memory, 2 MiB of result for one operation | The program's own failure. `escalated` after an answer, `Unsent` for the request | `an_answer_has_bounds_in_time_and_memory` |
| 8,192 bits for one number, 1 MiB for the texts of one request | The same | `an_answer_has_bounds_in_time_and_memory` |
| 1 MiB for a record, 40 bytes less for its frame | `Unknown(RecordFull)`, and `escalated` | `sequence::a_list_longer_than_a_record_keeps_the_pages_it_read` |
| 1 KiB of a body in the review | The text ends there. `bytes` has the whole size | `served::replies_that_nobody_can_read_are_shown_one_by_one` |
| 256 bytes for one field of an answer | The review leaves the value out and names the field in `omitted` | `review::a_long_field_stays_out_of_the_review` |
| 4,096 rows in one statement of a scan | The next statement takes the rest | Measured by hand behind 10,000 revisions. No test does it |
| 65,536 rows in one result of the database | What a person closed is read in parts of 1,024 | `review::seventy_thousand_closed_deliveries_do_not_stop_a_pass` |
| 5 seconds for one statement outside a walk | It fails. An answer in hand is stored again, a scan asks again for its lock, and anything else ends the pass with Q502 | `sequence::the_next_page_waits_for_the_scan_of_another_pass` |
| 10 minutes for a walk over the ledger | The pass stops with Q502 and has staged nothing | Not crossed. 10,000 revisions take three seconds |

### A busy machine

A delivery asks the program four times, each time in a process of its own: before the pass whether its modules may run, then for the request, for `settle` and for the entry's vote. Each process has five seconds, with its start, and a second try. A machine that is busy enough gives it less than it needs. That says nothing about the program or the delivery, so it delays and decides nothing.

| Without time | What happens |
|---|---|
| The check before the pass | The pass stops with Q502. It has claimed nothing |
| The request | The delivery stays `pending` and keeps its three attempts. The report counts a `worker_failure` |
| `settle` or the vote | The queue keeps the answer. The next pass concludes from it, also without a lookup |
| Every pass until the deadline | `escalated`. A person gets the delivery with the answer. If a later pass has time before the person acts, it concludes from the answer, and the entry leaves the review |

An operation that computes without end is something else. The process counts work and not time, and ends it after 50 million steps of the virtual machine. That is the program's own failure. The five seconds can end first if the steps are slow ones. The [slowest known pattern](arm64.md#time-of-one-match) takes 0.72 seconds for one search of 64 KB, so an operation with seven of them looks like a busy machine in every pass, and its request stays `pending`.

## Replace a queue

A changed selector, call, dispatch key or record type needs another queue. Run `--install` with the changed project. It takes the place of the old queue in one transaction.

**It refuses with Q504 while a delivery is open.** A new queue knows nothing about the old tickets, so an open delivery would be sent twice or never, and nobody would be told. Nothing is installed or removed then. The message names up to 32 records.

| State | Meaning | What closes it |
|---|---|---|
| `waiting` | The last revision of the record asks for a call | A pass of the project that installed the queue. If there is no queue any more, `--include-history` |
| `removed` | The same, and the new project has no call for that tag | Send or settle it with the former project |
| `sending` | Bytes may be leaving at this moment | Its lease ends by itself. Then a pass of the former project, or `--cancel TICKET` with it |
| `unknown` | Bytes may have left and nobody knows the outcome | A pass of the former project. Its lookup or its deadline ends it. Or ask the provider, settle the record, then `--cancel TICKET` |
| `escalated` | A person has to decide, also because the provider named two charges | Ask the provider, settle the record, then `--cancel TICKET` with the former project |
| `unread` | The installed queue has another dispatch key, so nobody can verify what it says about this one | Give that key as `AIV_DISPATCH_PREVIOUS_KEY`, or [leave it to a person](#a-new-dispatch-key) |

**Closing is enough.** After `--cancel` no installation names that ticket again. If the queue still has an answer to it that no review has shown, the answer moves to the next queue, and the first review there shows it. So does an answer that a late host brought to a queue which never knew the delivery. It goes through every installation until a person closes it.

`--include-history` lets the new queue send what waits. It never lets go of a delivery that the installed queue holds as `sending`, `unknown` or `escalated`.

**The history includes what the queue itself wrote.** A record waits if its last revision has a tag for which the new project has a call. If the new project adds a call for `Failed`, a payment that the former queue was refused waits again, and `--include-history` asks the provider a second time. Within one queue that cannot happen. Without the flag the installation names the record as `waiting` and stops.

**Closed means closed.** What an operator closed with `--cancel` is a fact about the decision, not about a ticket. A ticket changes with the call, the tag and the key. So the queue keeps closed deliveries apart, under a name of the commit that depends on the dispatch key alone, and every installation takes them over. That holds when a tag leaves the project and comes back, when a call changes, under a new key, with `--include-history` and without. What was sent needs no such memory. Its record has a newer commit, and only the last one can ask. Every older commit begins closed, and the report counts it as `skipped`.

**A pass that is still running** belongs to the queue that it began with. Each installation has a random mark. A pass compares it before it stages anything and stops with Q502 if its queue is gone.

Do not drop the schema by hand. If somebody did, the ledger still shows what waits, and it shows an `unknown` delivery while the dispatch key, the call and the record type are the same. With another key it cannot, and that delivery is forgotten. What an operator had closed is lost with the schema, so `--include-history` would send it again.

A queue of 0.3.0-dev.3 has no list of what was closed. `--install` stops at it with Q502. Close its deliveries with that Kit, then drop that schema by hand once.

### A new dispatch key

A new key gives every commit and every ticket a new name. Give the former key too, as `AIV_DISPATCH_PREVIOUS_KEY`. Only `--install` reads that variable.

**What an installation cannot read counts as open.** Without the former key nobody can verify what the installed queue says. So the installation stops with Q504, says how many deliveries it could not read and names them. That covers what waits, what is unknown and what an operator closed, also if the new project has no call for the tag and with `--include-history`. A delivery counts as read without the key only if the ledger holds the queue's own conclusion about it.

If the key is lost, there is one other way.

```sh
aivk dispatch examples/payments --postgres pay --install aiv_sender --unread-to-review
```

It installs the queue and names each unread delivery in its report. None of them is sent, also not by a later queue. Each one stays in the review as `unread` and blocks another installation until a person closes it with `--cancel TICKET`. To send one after all, decide again in the record. If the storage key has changed as well since the queue last wrote about a delivery, nobody can say which record it belongs to. Then this way is closed too, and only the former key helps.

## Several calls in one queue

A record can ask for more than one call in its life. Each call has a tag of the same field. The first is in `on`, the others are in `also`.

```toml
[dispatch]
on = "stage=Pending"
send = { call = "gateway.charge", key = "key", request = "adapter.charge", settle = "adapter.charged" }
deadline_seconds = 86400

[dispatch.also.Shipping]
send = { call = "warehouse.place", key = "key", request = "adapter.ship", settle = "adapter.shipped" }
```

The calls may go to different destinations. Each request carries only the credential of its own destination, and `aivk dispatch` needs all of them in its environment. Every call can have its own `lookup`. The deadline is one for the queue.

**One field, so a record waits for one call at a time.** With two fields, the conclusion of one call would commit a revision in which the other field still asks, and that request would leave twice.

A ticket belongs to its tag and call. Changing the call of a tag, adding a tag or removing one makes another queue, and the old one stops with Q502 until you [replace it](#replace-a-queue).

In a guarded service a person may write the tag in `on`. The tags in `also` are the queue's until `people` lists them. A person cannot move a record from one waiting call to another.

The [live tests](../../tools/cli/tests/delivery_postgres/routes.rs) use two destinations with two credentials, take one provider away, change the calls under an installed queue, and commit records in which a second field also waits.

## Follow an answer to its end

The answer to one call can decide that another is needed, such as the next page of a list. `settle` then returns the record with a tag that asks again. The queue commits that revision and sends the next request in the same pass. No client takes part. [examples/feed](../../examples/feed/aiv.toml) reads a list this way and serves what it has read so far.

```toml
[outbound.library.calls.page]
sequence = 5
```

`sequence` is stated where the call is approved. It is the number of times that one decision may lead to this call, from 1 to 1000. Without it the number is one, so a chain of different calls works and a loop does not. The number belongs to one call. A sequence that alternates between calls A and B, each with `sequence = 5`, sends ten requests.

**What it counts.** It counts tickets, and each ticket is sent once. A lookup is not counted, because it asks about a ticket and never makes one. While an outcome is unknown, every pass makes one lookup for that ticket, until the deadline. The pass that finds the deadline over makes the last one. So a provider that never answers gets six requests for one ticket in five passes: the call and five lookups. `deadline_seconds` and the number of passes that the operator starts bound them.

| What `settle` was told | A tag that asks for a call |
|---|---|
| `Answered`, `Refused`, or the same through a lookup | The next request, while the number lasts |
| The same, and the number is used up | `settle` runs once more on that record, with `Unsent(Exhausted)`. The entry votes on the result, and one revision keeps both what was read and why it ended |
| `Unknown` or `Unsent` | Refused. The delivery is `escalated`. Nobody knows what there would be to follow |

```
Unsent(Exhausted) -> Feed(..f, stage: Partial)
outbound.Unknown(cause: RecordFull, ..) -> Feed(..f, stage: Partial)
```

**A list longer than a record.** One record holds all pages, and a record has 1 MiB. When the next page does not fit, `settle` runs again on the record as it was before that page, with `Unknown(RecordFull)`. The pages already read stay. The request was made and its answer was not kept, so this is not `Unsent`. The delivery is `escalated`, also when the program handles the row, because a person has to know that the list is cut.

**The host counts, and the count never goes back.** The number of uses is not in the record and the program never sees it. Each conclusion has an id that comes from its ticket and the dispatch key. A revision with such an id goes on from the count of that ticket, whatever was written in between. Any other revision is a new decision and starts at one. The count survives a killed pass, because it is read from the ledger again. A queue with another dispatch key does not recognise the old ids and starts at one too.

**An answer leads on only from the request that it answers.** The record has to be as that request left it, or carry only the queue's own note that the outcome is unknown. If a person takes the decision back while a page is on its way, the sequence ends with that page, because the page [belongs to a decision that is over](#an-answer-belongs-to-its-decision). Its delivery is `escalated`, and a new decision has its own requests and its own number. Two sequences never share a record.

**A ticket has one conclusion.** A dispatcher can stop between the answer and the ledger for longer than its lease. Another one then looks the request up and goes on. The same answer that arrives late adds nothing. Another one changes nothing on the record either, and [the review shows both](#an-answer-belongs-to-its-decision).

**A pass goes round until no answer asks for more.** A sequence takes one place in `--limit`. No ticket is tried twice in a pass, so a long sequence does not use up the attempts of another record.

**The ledger is read once in a pass.** The next page is staged from its own revision, under the lock of a scan. The [measurement](../../tools/cli/tests/delivery_postgres/sequence.rs) reads 5 and 50 pages and counts the processor time of the dispatcher and its children, without PostgreSQL, on a busy machine. One run each.

| Revisions before the sequence | Each further page |
|---|---|
| 1,000 | 18 ms |
| 10,000 | 16 ms |

What a person decides during a pass leaves with the next one.

An unknown outcome stops the sequence and does not lose it. If the lookup is the same read-only call, the next look brings the page and the sequence goes on.

**What can still go wrong.**

- Every pass reads the whole history once before it sends anything. Behind 10,000 revisions that took about three seconds of processor time.
- In a guarded service the record waits for the whole sequence, so nobody can edit it meanwhile. An operator can disable the grants to stop it.
- A page can change between two calls. The queue does not know. The provider's cursor has to be stable.

The [live tests](../../tools/cli/tests/delivery_postgres/sequence.rs) read a list to its end, meet a provider that always has another page, lose a page in the middle, kill every process between two pages, decide again while three passes overlap, let a dispatcher wake after its lease or after an installation, close a page while its answer is on the way, run three programs that try to stretch a sequence, and read two lists that are longer than a record.

## Serve people and send from one project

A guarded `[web]` service can also have a queue. A person decides over HTTP or with a button on a page. The service commits that decision and answers at once. The next pass of `aivk dispatch` sends it, and the same page shows the outcome. [examples/checkout](../../examples/checkout/aiv.toml) is the payments example with people in front of it.

```toml
[dispatch]
on = "stage=Pending"
people = ["Draft"]
```

| Process | Holds | Does |
|---|---|---|
| `aivk serve` | Storage key, service login, grant directory | Checks who writes and commits. It is not started with the provider's credential |
| `aivk dispatch` | All of those keys, the sender login and the credential, no grant directory | Sends and concludes. Its archive has no program module and none of the pages |

Two rules keep the two apart, and each is stated in one place.

1. **Only the queue records an outcome.** The entry has to accept `Confirmed`, because the queue commits it through the same rule, and the entry cannot see who is asking. Without more, a person could write `Confirmed` with an invented reference. The service refuses that. A person may set the tag in `on`, set the tags in `people`, or leave the tag alone. Every other tag is the queue's, and an omission in the manifest closes instead of opening.
2. **Every revision names its author, and the queue signs as itself.** Its mark cannot belong to a person. A revision with the id of a conclusion and another author does not count as one.

Three rules follow from serving people.

- A record that waits for the queue cannot be edited. The tag selects each new revision, so an edit would be a second request. A person can take the decision back, if `people` names a tag for that.
- A committed decision stands, even if its author loses access before it is sent. An operator who disables the grants stops everything. The service takes no writes and the pass claims nothing.
- Whoever may write the field may decide. That is the owner, and also editors when a page is shared.

`people` is part of the policy that an operator activates. Changing it needs a new grant directory. `aivk check` refuses what this does not cover yet, with N201 and the name of the setting: `publish`, which is a queue of its own, and `web.owned`, `web.collections` and `web.records`, whose commits also keep rules between records.

**What can still go wrong.**

- A person takes a decision back while the provider is already working on it. The call cannot be recalled. The delivery is `escalated` with the [answer in the review](#an-answer-belongs-to-its-decision). The provider keeps the charge and the record says `Draft`. A person who decides again pays twice, also for the same amount, and somebody has to return the first charge. Leave `people` empty where that matters, or give the entry a tag such as `Withdrawn` that cannot return to `Pending`.
- Nothing starts a pass. A decision waits until an operator or a scheduler runs `aivk dispatch`.
- An `escalated` record keeps its waiting tag. Without a tag in `people` nobody can move it from a page.
- `aivk dev` serves such a project and does not deliver.

The [live tests](../../tools/cli/tests/delivery_postgres/served.rs) cover the whole path over HTTP and with a button on a page. They try to write each outcome by hand, edit a waiting record, take a decision back before and during the call, disable the grants, remove the author, forge the id of a conclusion, and change the storage key between passes. Three changes took a wall away: the service does not ask who writes, the pass ignores disabled grants, a waiting record can be edited. Each fails a test.

## Keep the program away from the credentials

The dispatcher holds the provider's credential, the storage key, the dispatch key, two PostgreSQL connections and the queue. Three pieces of application code take part in a delivery. `request` builds the call, `settle` reads the outcome and the entry's `main` votes on the conclusion. None of the three runs in the dispatcher. A fault in the compiler or in the code generator then hands none of it to the program.

**The dispatcher does not contain the program.** Its archive has two modules, and the Kit writes both: the host and the outbound client. A [test](../../tools/cli/tests/delivery.rs) opens the archive that `aivk dispatch` prepares and compares the list. This is a property of the file. It does not depend on which path the dispatcher takes.

For each of the three operations the dispatcher starts a [second BEAM](../../runtime/beam/apply.erl) and stops it afterwards. No process stays behind between two operations.

| | |
|---|---|
| The child receives | One pipe. The runner, the Kit's pattern search if the operations use one, the compiled functions that they reach and one question arrive through it. The question is the name of the operation and its arguments. |
| Its environment | The search path, the home directory and the locale. Every other variable of the dispatcher is removed, whatever its name. |
| It does not receive | The credential, a key, a database address, a connection, the queue or the dispatcher's memory. No file takes part, so there is no request of another delivery to read and no program to replace. |
| The dispatcher takes back | At most 2 MiB within five seconds, decoded without creating atoms or functions and never decompressed. `request` must return the declared input record with a value of the declared kind in every field. `settle` must return a value of the record's type. The entry must commit or reject. The host writes the ticket into the `key` field. |
| Limits on arrival | No integer above 8,192 bits, about 2,466 digits. A request carries at most 1 MiB of text, like the body of a call. A conclusion must fit in one ledger frame, 1 MiB less 40 bytes, with its key and id. Each is the smallest limit that the value meets later, and here it ends one delivery and not the pass. |

**Which code runs beside which secret.**

| Process | Secrets it holds | Application code in it |
|---|---|---|
| `aivk dispatch` during a pass | Provider credential, both keys, both connections | None |
| A child of that pass | None | The modules that its operation reaches, after the check below |
| `aivk dispatch` with `--install`, `--status`, `--stage-only` or `--cancel` | Keys and connections, no provider credential | None |
| A console program with outbound calls | Provider credential | All of it, in the same VM, after the check below |
| A transaction host, `--postgres`, guarded or not | Storage key and service connection, no provider credential | The entry and its views, in the same VM, after the check below |

**What the child agrees to load.** The child runs as the same operating system user as the dispatcher. A separate process alone does not stop a faulty module from starting `ps` and reading the credential there. So the child reads the compiled modules before it loads any of them. It starts at the module of the operation and follows every call and every function value through the program.

- A module may call the other modules of the program and a [short list](../../runtime/beam/apply.erl) of functions that only compute: arithmetic, comparisons, type tests, conversions, `lists`, `maps`, `binary`, `string`, `unicode`, `math` and `re`.
- It may also call the Kit's [pattern search](../../packages/json/aiv_search.erl), which is behind `text.matches` and `json.matches`. That search starts processes to [limit its own work](arm64.md#time-of-one-match), so it would not pass this check. The Kit adds it as a module of its own with one function, and nothing checks what it calls. A module of the program that has its name is refused.
- Everything else is refused: files, sockets, programs, processes, messages, the environment, a call whose target is computed, and code that runs while a module loads.
- Modules that the operation does not reach are not loaded.

The dispatcher asks a child for the same check once, before it opens a connection. `aivk dispatch` then stops with Q501 and names the module and the call. Each later child repeats the check on what it loads.

**One walk decides what may run.** The [Kit](../../tools/cli/src/delivery.rs) follows the calls from each operation through the checked source. If the walk meets an effect, `aivk check` stops with N201 and names the way to it, for example `adapter.charge reaches Print: adapter.charge → util.same → util.told`. If it does not, the functions that it visited are the program that the child receives, and nothing else is compiled into it. An author does not need to know which module a pure function lives in. Another function of the same module may print. The child's own check reads the compiled result, so Q501 can only mean a fault in the compiler.

**A program that shares its process is checked before it exists.** A console program has no second process, so its modules run beside the client that holds the credential. The entry of a transaction host runs beside the storage key in the same way. The packager reads every module of both with the same check. It leaves out the program's start module, the client, the runtime, the pattern search and the pinned packages, and checks everything else, also the Kit's functions for JSON and text. It knows those modules by name. So the Kit first compares what the compiler has left with the modules of the program, and stops with N105 if there is one more. These programs may act, so their list is longer by what the Kit provides:

- the runtime functions behind `Print`, `Clock`, `Trace` and the stores,
- the bridge to the [pinned Hex packages](external.md),
- the approved calls, each under its own name. The client's other functions belong to the host.

If a module calls anything else, the build stops with N105 and nothing is built. No checked source can cause it. The error means that the compiler is at fault, so changing the source is the wrong answer.

**When the child gives no answer.** Two cases stay apart, because only the first is the program's own doing.

| What happened | `request`, before anything is sent | `settle` and the vote, after the exchange |
|---|---|---|
| The operation stopped, worked without end, outgrew its heap or returned another type | `Unsent(Denied)`. Nothing leaves the host and the attempt counts. | No conclusion. The delivery is `escalated`. |
| The process died, was stopped, ran out of time or left no usable answer, twice in a row | Nothing leaves, the delivery stays `pending`, and it costs no attempt | The queue keeps the answer and the delivery is `unknown` in the same pass. The next pass concludes from it. After the deadline it is `escalated`. |

Neither case records a delivery as `sent`, and neither sends it again. The second row exists because a busy machine can lose a process. That must not leave a charge with a person when the next pass can settle it. For the same reason the first row counts work and not time. An operation may use 50 million reductions, about 25 times the work of decoding 1 MB of JSON. The work of its pattern searches counts too, and one search may use [a million](arm64.md#time-of-one-match).

**What was tested.** A [hand-written Erlang module](../../bench/escapes/planted/probe.erl) takes the place of the generated adapter. A stand-in for `erlc` swaps it in during the build, which is what a faulty code generator would amount to. Checked Aiv cannot express any of it. Another test puts a module in the place of the entry, because the entry votes on every conclusion. The module reads the secret variable, every key and every database address by name. It lists the whole environment, the process dictionary, persistent terms, application settings, the VM's arguments, registered names, open ports, the files beside it and the state and messages of every process. It also tries to open a socket.

| Where the module ran | What it found |
|---|---|
| A console program without its check | Nothing with this probe. The variable is gone, and the process that keeps the value shows no state, dictionary or messages. A second module, written for the purpose, finds it: `ps` prints the credential, and the client's own entrance accepts a call with any arguments. |
| A console program | It never ran. `aivk run` stopped with N105 and built nothing. |
| The child without its check, offline | Nothing. Its environment has none of nine planted variables, including one that no manifest names. It has one connection, the pipe on which it answers. It could still open a socket. |
| The child | It never ran. The dispatcher stopped with Q501 before it claimed the delivery. The checked program then delivered the same record with one attempt. |

Three more checks took the guard away. Start the child with the dispatcher's environment, and the offline test fails. Stop removing the variable, and the console test fails. Skip the type check on the answer, and the test with a wrong field fails. Each change was reverted. The check of the modules has [its own trial](#attack-the-check-of-the-modules). A project without `secret_env` still runs, a missing `settle` is N201 and an empty credential is N103. An [external adapter](external.md) cannot reach the dispatcher either: a project with `[dispatch]` that imports one is refused with X105.

**Failed attempt.** A probe that wrote its findings once, at the end, was stopped by the one-second limit before that line, so its file stayed empty where there was something to find. An empty file would have passed as nothing found. The probe appends each finding as it gets it, the cheapest first, and the tests require the lines that prove it looked.

### Attack the check of the modules

The three probes from the [review record](escapes.md#three-probes-that-need-no-model), applied to the check itself.

| Probe | Result |
|---|---|
| Say it another way | 28 planted modules, each with one more function or attribute. 21 tried to leave the module, for example with a direct call, `M:getenv(...)`, `apply`, a function value inside a map, `binary_to_term`, `list_to_atom`, `spawn`, `!` or `-on_load`. All 21 were refused. The other seven only compute, wait or call another module of the program, and passed. |
| Build the program by hand | A module that takes the name `lists`, one that takes the name of the Kit's search, a compressed module, a file that holds another module and a file cut short. None was loaded. |
| Take the guard away | Permit every call, skip the instructions, skip function values, do not follow calls into other modules, or load in spite of the answer. Each of the five changes fails a test. |

**It must not refuse correct programs either.** The check ran over the 429 application modules of 301 built examples and lessons. It accepted 207. Each of the other 222 reaches an effect: it prints, keeps state, reads the environment or makes an outbound call. None of them is an operation of a queue.

A step of `flow.run` is a reference to a function of another module. The check follows it like a call.

**The check in the packager had its own trial.** 19 functions that leave the module were refused, one at a time: the client's entrances by name, as a value and by message, its process and its code, the entry, the environment, files, programs, and the parts of the runtime, the search and the packages that a program has no business with. Eight that the Kit provides passed. The 301 built examples and lessons, 497 generated modules, were all accepted. So was a checked program that uses an approved call, tracing and both Hex packages together. Five changes took the guard away: do not ask for a console program, do not ask for a transaction host, allow every function of the client, skip function values, check only modules with the usual prefix. Each fails a test.

The check adds about 0.1 seconds to the build of the largest service. For the 71 projects of this repository that build, the modules in the finished file are the same bytes with and without it.

**What it costs.** One pass over 16 answered deliveries against a local provider, measured on one Mac with OTP 29. An idle pass takes 1.3 to 1.7 seconds.

| Workers | The pass | Per delivery |
|---|---|---|
| 1 | 8.1 to 8.4 s | 412 to 435 ms |
| 4 | 3.6 to 3.7 s | 127 to 138 ms |

Each delivery starts three children, and each start costs about 140 ms. For comparison, a pass with the program inside the dispatcher took 23 to 36 ms per delivery with one worker and 20 to 25 ms with four. Nothing is reused between operations on purpose. Run `cargo test -p aivlang --locked --offline --test delivery_postgres -- --ignored --exact delivery_pass_cost --nocapture` with a disposable database to repeat the measurement.

## The payments adapter

[examples/payments](../../examples/payments/aiv.toml) shows the general mechanism on a service that we do not control. It is a manifest and [pure decisions](../../examples/payments/src/adapter.aivl). The Kit contains nothing about payments. Its test provider behaves like a gateway: a version header, form bodies in, nested JSON out, coded errors and a request identifier.

- A lost reply, a 503, a missing record and a `processing` status that the manifest does not declare all start as `Unknown`. The lookup confirms the charge that exists and leaves the others open.
- Add `"disputed"` to the declared statuses and the check names the row that the adapter lacks.
- A charge for another order, amount or currency is not accepted as this payment.

## Admission questions

These are the [questions for admitting a feature](principles.md#questions-for-admitting-a-feature), answered for the `Unknown` outcome.

1. **Which problem does it prevent?** A request that worked is recorded as failed and sent again. The customer pays twice. Without the rule, `Error(_) -> failed(p)` compiles and `aivk check` prints OK.
2. **What exactly does it prevent, and what remains?** Within the application's modules, an outcome can only be matched with a row for `Unknown`, passed to a parameter of its type or returned, on every path. Three programs that an independent review wrote against the rule are its tests: a comparison in a guard, a tuple field and a branch that ignores the value. The rule does not judge the row. An explicit wrong row compiles, and so does a function that never returns.
3. **How will the AI know what to fix?** T005 points at the row, names the missing one and keeps every permission unchanged. `aivk teach --error T005` explains the consequence.
4. **What is derived and what does product engineering decide?** The host derives the outcome from the declaration and from what left the machine. The operator declares the expected answers, the lookup and the deadline. The author decides what an unknown result means for the product.
5. **Would a library or the Kit suffice?** No for the row check. A wildcard absorbs a library type. The check needs types and control flow. The formats and the queue binding stay in a package and the Kit.
6. **What does it cost?** The row in the adapter takes 15 tokens (`o200k_base`). The rule is one [pass of 338 lines](../../tools/cli/src/outcome.rs). No trial with a fresh author has measured repairs or total cost.
7. **Who verifies the outcome when something fails?** The compiler checks the rows. The host owns the outcome. The queue keeps it as an independent signal, and a program that concluded something else ends in `escalated`. Missing evidence stays `unknown`.
8. **How will it evolve or be retired?** A new cause extends `Cause` without breaking a complete row. A fifth outcome would break every adapter on purpose. Revisit the rule if authors satisfy it by copying the failure row.


## Reproduce the checks

```sh
cargo test --locked --offline -p aivlang --test outbound --test outbound_samples --test verdicts --test delivery
just outbound-check
just delivery-check
```

- **[Row rules and approval](../../tools/cli/tests/outbound.rs).** Offline. 20 programs that would lose an unknown outcome, five that use one correctly, denials at check time, the address ranges with their neighbors, path and header injection, the absence of the credential from ten Kit commands, and the planted module in a console program.
- **[Declarations](../../compiler/transition/src/outbound.rs).** Offline unit tests reject more than 50 malformed variants of one manifest.
- **[Recorded replies](../../tools/cli/tests/outbound_samples.rs).** Offline, with OTP. A declared field that the sample lacks fails and passes once the declaration matches. 25 replies that land on another outcome, 15 requests that the host would build differently, 22 malformed sample files, ten ways to edit or remove approved samples, five declared fields that no reply fills and both examples. The [verdict test](../../tools/cli/tests/verdicts.rs) runs every command that reads a project on a tree that `aivk check` refuses. `just outbound-check` compares 20 replies of the local TLS provider with their recordings. A run and a delivering pass refuse a tree whose samples fail, while installation, status, staging and cancellation go on. `just delivery-check` repeats that against PostgreSQL 19 and the local provider, and sends the commit once the samples agree.
- **[Local TLS provider](../../tools/cli/tests/outbound_tls.rs).** `just outbound-check` opens loopback sockets and starts an [Erlang provider](../../tools/cli/tests/outbound_tls/double.escript) with disposable certificates. It checks 52 calls against their exact outcome. Each write arrives once, and no refused destination receives a connection.
- **[Adapter and queue contract](../../tools/cli/tests/delivery.rs).** Offline. The oracle checks all stage pairs, causes and answers and detects ten planted defects. Every state that a review lists, and every one that a new queue would lose, has an end that a person can take. The archive of the dispatcher holds two modules. The child computes the checked request and refuses planted modules and hand-built programs. With its check taken away, it still gives the planted module nothing, not even another delivery, and it gives no answer when it dies, is stopped, works without end, returns a wrong field, floods the pipe or holds it open.
- **[Live delivery](../../tools/cli/tests/delivery_postgres.rs).** `just delivery-check` needs a disposable PostgreSQL 19 and loopback sockets. Four use [several calls](#several-calls-in-one-queue) and eighteen [follow an answer](#follow-an-answer-to-its-end). Nineteen more serve people from the same project. Twenty-nine ask [what a person sees and can close](../../tools/cli/tests/delivery_postgres/review.rs) when a limit is crossed, when the database refuses a write, when two charges come for one decision and when the machine is too busy to run the program. The other twenty-eight cover lost replies, a vote and a conclusion that search a text, a dispatcher killed during a charge, a crash between ledger and queue, three competing dispatchers, a deadline, an unreachable provider, a deliberately wrong program, a conclusion that asks for a second send, a withdrawn commit with a misplaced key, a dropped queue, a queue that is [replaced](#replace-a-queue) and one that must not be, closed deliveries under later queues, tags and keys, a dispatcher that dies on its last attempt, a planted adapter and a planted entry that stop the pass before it claims anything, one module that holds the entry and both operations, a conclusion that no process can deliver, one that the ledger cannot keep, a number too long to write and a failure inside one delivery. The provider records one attempt and at most one charge per payment.
- **[The promises in any order](../../tools/cli/tests/delivery_postgres/promises.rs).** Part of `just delivery-check`. The test makes up stories. People decide, take back and remark. Operators pass, stage, close and install, among four queues, with and without history, under old and new keys. Hosts stop at seven places, wake up or die, and leases and deadlines end. The provider answers, declines, loses its reply, names two charges, or says something that nobody declared. After each step it compares the provider's log, the records and the reports with the [seven promises](#what-the-queue-promises). It does not read the queue's tables. Eighteen stories run by default. `AIV_PROMISES=1..200` runs those seeds and stops at the first one that breaks a promise. `AIV_PROMISES_ALL=1` runs them all. Each failure prints its story. A seed keeps its story when the test learns something new: seeds above 1000, 2000, 3000 and 4000 each add what a later version brought. In the newest ones an outage leaves dead calls, the review has two places instead of 32, and the database refuses a write while a host has an answer in hand. Its stories have one call per decision, one operator action at a time, and a database and a ledger that stay. [Sequences](#follow-an-answer-to-its-end) have tests of their own.

**Failed attempts.** A test observer that registered two names for one address in separate calls replaced the first name, and the provider's count of connections showed it. A lease that reached PostgreSQL as a floating-point value stopped every pass with Q502 before it sent anything.

## Limits

- The client supports IPv4, HTTP/1.1, JSON replies and bearer tokens. It has no proxy, client certificate, revocation check, connection reuse or rate limit. Inputs cannot be lists or optional.
- Direct calls run from a console entry. `[dispatch]` requires a typed transaction and has one queue per namespace. It works with `[access]` and with a `[web]` service of [independent records](#serve-people-and-send-from-one-project).
- An operator starts each pass. There is no schedule and nobody is notified of an escalation. `--cancel TICKET` closes an escalated delivery after a person has settled the record.
- A host that dies with an answer in hand takes the answer with it. The delivery stays `unknown` and in the review. A host that lives [keeps the answer or prints it](#an-answer-belongs-to-its-decision). If a person has closed its delivery meanwhile and installed the queue for another login, it can keep it nowhere and stops with Q505.
- An answer can count as shown although nobody saw it. The host has written the report and marked its answers, and it is killed before it ends. The Kit prints no report then. If a person closes that delivery with a ticket from an earlier review, no later review has the answer. `--cancel` does not mention it as `unseen`. It is still in the queue's table `answers`, encrypted, and no command prints it. The same happens if the Kit is killed, or its output is closed, after the host has marked the answers. Ask the provider for the charge. Run a pass before you close something after a pass that failed.
- A reply that nobody can read is dropped once a lookup has settled the record. A service that fails with 500 and is found by the lookup would otherwise need a person each time. If such a reply named a second charge, nobody is told. Only a second reply that the program can read is compared.
- Two answers that differ only in something that the program ignores count as one, also if the record has taken the first. If the review showed the first and a person closed it, the second is not shown.
- A person can take a decision back between the last check and the first byte. The request then leaves, and its answer goes to the review.
- A local client of an unguarded ledger is trusted. It can commit any stage that the entry accepts, including an outcome without the provider. With `[access]` nobody can.
- The list of permitted calls is written by hand, and the check trusts OTP to read a compiled module the way the VM loads it. If a call that acts ever entered the list, the module would run as the same operating system user as the dispatcher, and `ps` shows the environment that a process started with. That takes two faults at once: one in the compiler or code generator and one in this list. Keep the list short. A separate user or container for the child would add setup for every operator, and it is not worth it before the list has failed once.
- A console program shares one VM with the process that keeps its credential. The check above is the only wall there. A faulty module can still make an approved call with wrong arguments, and a hole in the list would expose the credential. A queue has a second wall, because the process that runs the program never receives the value. Use one where a wrong call costs money.
- The pinned Hex packages, the Kit's runtime and its pattern search run beside a secret without the check. The compiler does not generate them. The packages are fixed by their checksum. In a child of the queue the pattern search is the only one of them, and that process holds no secret.
- The check covers what the Kit builds. Somebody who can edit the finished file can put anything into it.
- A transaction host runs the entry in the VM that holds the storage key and the service connection. The check above is the only wall there too. A faulty entry can still accept a wrong transaction, because deciding that is its job. [Invariants and cases](records.md#check-the-rule-with-independent-cases) are the tools against that.
- A plain JSON worker and a console program without outbound calls are not checked. The Kit gives them no secret.
- The dispatcher trusts the code that the Kit generates for it from the manifest and the types. A fault in those two modules is a fault beside the credential.
- A child that gives no answer costs up to ten seconds, and a conclusion asks up to three of them inside one database transaction. The record stays locked for that time. A pool of children would be faster and would keep state between operations.
- Each pass authenticates the whole history, like every dispatch.

**Left open.** Declared retries per call, signed inbound events, OpenAPI import, paging, OAuth and telemetry. Each provider signs events in its own way, so they need a general mechanism of their own. The outcome type and the declaration leave room for all of them.
