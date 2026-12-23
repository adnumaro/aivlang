# Outbound calls and unknown outcomes

An external service can time out, answer with an unexpected body or fail with a status that nobody foresaw. The request may still have worked. Aiv gives that situation a type. Every outbound call returns one of four outcomes, and the compiler accepts it only where `Unknown` stays visible.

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
| `Status = ["accepted", "shipped"]` | A closed set. The program receives constructors such as `Accepted`. Write `shop.Accepted` only if another module declares the same name. Another text makes the reply unknown. |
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

The cause is `Timeout`, `Interrupted`, `TooLarge`, `Unexpected` or `Status(Int)`. A declined card is `Refused` with its code. A broken service is `Unknown` with status 503. A 402 page from a proxy is `Unknown` too, because its body is not the declared error.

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

A `let` can give it a name first. The name must then reach one of the three uses **on every path**. This function is rejected, because the first row answers without looking.

```aivl
rush key units!Http<shop> =
  let r = shop.place(key,"s",units)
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

`timeout_ms` covers all steps together. `max_bytes` bounds the reply. A test destination sets `test_loopback = true`. It reaches loopback addresses and nothing else, so a test manifest cannot contact a real provider and a production manifest cannot be pointed at the local machine.

`secret_env` names an environment variable. The host sends its value as a bearer token. It reads the value once, before a module of the program is loaded or called, keeps it in a process of its own and removes the variable. Later calls in the same process authenticate from the kept value. The compiler never reads the value and rejects names that start with `AIV_` or `ERL_`, toolchain variables and the storage key. Two artifacts built with different values have identical members. A reply that repeats the token in a declared text is `Unknown`, including a JSON-escaped spelling. A kept header that repeats it is dropped. The host cannot recognize a transformed copy such as Base64. By default it trusts the system roots. Set `AIV_OUTBOUND_CA_FILE` to an absolute PEM path to trust only those roots.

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
- `request` and `settle` run in [another process](#keep-the-program-away-from-the-credentials) with a limit of one second and a bounded heap. An operation that never returns counts as no conclusion, and the delivery is escalated.

A client can still ask for a second request. If the entry lets it commit the selected tag again, that commit has its own ticket, also while an earlier delivery is `unknown`. Make the entry refuse that transition, as the example does.

A lookup must use GET. It settles a delivery only when its own outcome is `Answered` or `Refused` and the program concludes something new. `evidence --inbox` fails with Q503 while a delivery is escalated. Each pass lists up to 32 records for review with their key, ticket and state.

## Keep the program away from the credentials

The dispatcher holds the provider's credential, keys derived from the storage key, the dispatch key, two PostgreSQL connection pools and the queue. Three operations of the application run during a delivery. `request` and `settle` run in another process that receives none of these. **The vote does not.** After `settle` returns a new value, the entry's `main` votes on it inside the dispatcher's own process.

| Operation | Where it runs | What separates it from the credentials |
|---|---|---|
| `request`, `settle` | A second BEAM, started for one operation | A process that starts without them |
| The vote, `main` of the entry module | The dispatcher's BEAM | The compiler's purity check, and no process boundary |

A fault in the compiler or the code generator that affects the entry module, or a module that it calls, therefore runs beside the credential, the keys, the connections and the queue. Before the vote the dispatcher removes the credential, the keys and the database addresses from its environment. The values stay in the memory of the same BEAM. The vote has one second and a bounded heap. Those limits contain a vote that never ends, not one that looks for a credential.

For each `request` and each `settle` the dispatcher starts a [second BEAM](../../runtime/beam/apply.escript) and stops it afterwards. It is the bounded observer of [`aivk witness`](../../tools/cli/src/witness.rs): a private directory, one file in, one file out, a time limit and a kill. No process stays behind between two operations.

| | |
|---|---|
| The child receives | The packaged program, with its entry module, without the generated host module and without the outbound client. One file with the name of the operation and its arguments: the ticket and the record for `request`, the record and the outcome for `settle`. |
| Its environment | The search path, the home directory, the locale and the temporary directory. Every other variable of the dispatcher is removed, whatever its name. |
| It does not receive | The credential, a key, a database address, a connection, the queue or the dispatcher's memory. The dispatcher reads only its exit status and the result file. It runs as the same operating system user, so [code that starts a program or opens a file](#limits) can go further. |
| The dispatcher takes back | One file of at most 2 MiB, decoded without creating atoms or functions. `request` must return the declared input record with a value of the declared kind in every field. The host then writes the ticket into the `key` field. `settle` must return a value of the record's type. The entry then votes on it in the dispatcher's process. |

The dispatcher loads the entry module, and each module that it calls, when it votes. At the end of a pass, after the deliveries, it checks that the modules named by `request` and `settle` of `send` are not loaded in its own process, and fails with Q502 if one is. The check does not look for any other module of the program. A project whose vote loads one of the two, because it is the entry module or the entry calls it, passes `aivk check` and fails here after it sent. The conclusion and the queue state are already recorded then, and only the report of the pass is lost. This follows from the code. No test runs it.

**When the child gives no answer.** Two cases stay apart, because only the first is the program's own doing.

| What happened | `request`, before anything is sent | `settle`, after the exchange |
|---|---|---|
| The operation stopped, ran longer than one second, outgrew its heap or returned another type | `Unsent(Denied)`. Nothing leaves the host and the attempt counts. | No conclusion. The delivery is `escalated`. |
| The process died, was stopped or left no usable file, twice in a row | The same | The worker stops like a sender that died. The delivery stays `sending` and becomes `unknown` when its lease ends. Each later pass asks the child again. After the deadline it is `escalated`. |

Neither case records a delivery as `sent`, and neither sends it again. The second row exists because a busy machine can lose a process. That must not leave a charge with a person when the next pass can settle it.

**What was tested.** A [hand-written Erlang module](../../bench/escapes/planted/probe.erl) takes the place of the generated adapter. A stand-in for `erlc` swaps it in during the build, which is what a faulty code generator would amount to. Checked Aiv cannot express any of it. No test of the dispatcher puts this module in the place of the entry module, so the results below say nothing about the vote. The module reads the secret variable, every key and every database address by name. It lists the whole environment, the process dictionary, persistent terms, application settings, the VM's arguments, registered names, open ports, the files beside it and the state and messages of every process. It also tries to open a socket.

| Where the module ran | What it found |
|---|---|
| A console program built from `3723904` | The credential, with `os:getenv` |
| The dispatcher on `3723904` | The credential, and both PostgreSQL connections as open ports. The keys and addresses were already gone. |
| A console program of this version | Nothing. The variable is gone, and the process that keeps the value shows no state, dictionary or messages. |
| The child of this version, offline and in a live delivery | Nothing. Its environment has none of nine planted variables, including one that no manifest names. Its only port is the VM's own. Its only file is the request it was given. |

Three more checks took the guard away. Start the child with the dispatcher's environment, and the offline test fails. Stop removing the variable, and the console test fails. Skip the type check on the answer, and the test with a wrong field fails. Each change was reverted. A project without `secret_env` still runs, a missing `settle` is N201 and an empty credential is N103. An [external adapter](external.md) cannot reach the dispatcher either: a project with `[dispatch]` that imports one is refused with X105.

**Failed attempt.** A probe that wrote its findings once, at the end, was stopped by the one-second limit before that line, so its file stayed empty where there was something to find. An empty file would have passed as nothing found. The probe appends each finding as it gets it, the cheapest first, and the tests require the lines that prove it looked.

**What it costs.** One pass over 16 answered deliveries against a local provider, measured on one Mac with OTP 29. An idle pass takes 1.3 to 1.7 seconds in both columns.

| Workers | Without the child | With the child |
|---|---|---|
| 1 | 1.9 to 2.0 s, 23 to 36 ms per delivery | 9.3 to 9.4 s, 494 to 504 ms per delivery |
| 4 | 1.8 s, 20 to 25 ms per delivery | 3.7 s, 144 to 150 ms per delivery |

Each delivery starts two children, and each start costs about 235 ms. Nothing is reused between operations on purpose. Run `cargo test -p aivlang --locked --offline --test delivery_postgres -- --ignored --exact delivery_pass_cost --nocapture` with a disposable database to repeat the measurement.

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
6. **What does it cost?** The row in the adapter took 16 tokens in the syntax of dev.3, against 8 for the wildcard that hid the case (`o200k_base`). The rule is one [pass of 338 lines](../../tools/cli/src/outcome.rs). No trial with a fresh author has measured repairs or total cost.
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
- **[Adapter and queue contract](../../tools/cli/tests/delivery.rs).** Offline. The oracle checks all stage pairs, causes and answers and detects ten planted defects. The child computes the checked request, gives the planted module nothing, and gives no answer when it dies, is stopped, returns a wrong field or forges the result file.
- **[Live delivery](../../tools/cli/tests/delivery_postgres.rs).** `just delivery-check` needs a disposable PostgreSQL 19 and loopback sockets. Its thirteen scenarios cover lost replies, a dispatcher killed during a charge, a crash between ledger and queue, three competing dispatchers, a deadline, an unreachable provider, a deliberately wrong program, a conclusion that asks for a second send, a withdrawn commit with a misplaced key, a reinstalled queue, a dispatcher that dies on its last attempt, the planted module during a delivery and a conclusion that no process can compute. The provider records one attempt and at most one charge per payment.

Four failures are worth keeping. The first test observer registered two names for one address in separate calls. The second call replaced the first name, and some concurrent calls ended before connecting. The provider's connection count made them visible. Later the queue's lease parameter reached PostgreSQL as a floating-point value that the embedded client does not encode. Every dispatch stopped with Q502 before sending anything. Finally the full suite rejected four new counters in the report of an ordinary inbox, which existing callers compare exactly. Only a queue for an external call prints them now. The fourth was a program that kept the selected tag after a lost reply. Without a lookup the second pass sent it again under a new key, and the provider recorded two charges for one payment.

## Limits

- The check for a reply that repeats the credential covers text fields only. A credential made only of digits reaches the program when a provider repeats it in a field declared as `Int`. Use a credential that is not a number.
- The client supports IPv4, HTTP/1.1, JSON replies and bearer tokens. It has no proxy, client certificate, revocation check, connection reuse or rate limit. Inputs cannot be lists or optional.
- Direct calls run from a console entry. `[dispatch]` requires a transaction without `[access]` or `[web]`, and one destination per namespace.
- An operator starts each pass. There is no schedule and nobody is notified of an escalation. No command closes an escalated delivery.
- A local client of an unguarded ledger is trusted. It can commit any stage that the entry accepts, including an outcome without the provider.
- The child runs as the same operating system user as the dispatcher. A faulty module could still start a program, read that user's files or open a new connection. `ps` shows the environment that a process started with, and removing a variable does not change that copy. A module planted by hand ran `ps` from the child and found the credential in six process lines, two of them the dispatcher's. That probe is not in the suite. For that, generated code has to start a program or open a file. Reading a variable is not enough. No operator setting closes it. The next step is a check of the child's modules before they load. The modules behind the example's `request` import three functions from outside the program, so a short list of permitted calls would refuse `os`, `file` and `gen_tcp`.
- A console program still shares one VM with the process that keeps its credential. The value is out of the environment and out of reach of inspection calls. Nothing stops a faulty module from replacing host code in that VM. Only the dispatcher has the second process, and its vote does not run there.
- A lost child costs up to ten seconds of a pass, and each operation adds about 235 ms. A pool of children would be faster and would keep state between operations.
- Each pass authenticates the whole history, like every dispatch.

**Left open.** Declared retries per call, signed inbound events, OpenAPI import, paging, OAuth and telemetry. Each provider signs events in its own way, so they need a general mechanism of their own. The outcome type and the declaration leave room for all of them.
