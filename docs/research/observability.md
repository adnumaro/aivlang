# Observability in Aiv

> **Frozen at 0.3.0-dev.15.** This chapter describes that version and gets no more changes. For the current version read [aiv/observe](../guide/modules/aiv-observe.md) and [Effects](../guide/pages/effects.md).

A client submits a publication, loses the reply and tries again. Two successful replies could refer to one change. To answer “Was it published twice?”, inspect the committed revisions and receipts. To answer “Who received it?”, look for separate delivery evidence.

## What each signal establishes

| Signal | What it establishes | What remains unknown |
|---|---|---|
| [`evidence`](evidence.md#collect-a-record) | Which project, declaration and optional live checks were sampled and which failed | Deployment identity, independent approval and operation between samples |
| [`witness`](reference.md#compare-a-boolean-decision) | Every changed input of a bounded Boolean operation is counted and the first example in each direction retained | Calling context and whether the change is intended |
| [`dispatch --status`](dispatch.md#inspect-without-delivery) | Local delivery and owner pairs match, with a count of retries and expired leases | External delivery and future recovery |
| [`audit --active`](access.md#verify-the-local-directory) | The validated local file matched the enabled grant binding at the check | Other servers, earlier membership, external issuer state and reviewer identity |
| `inspect`, `describe` and `protocol` | Checked grants, reachable effects, direct calls and possible protocol steps | Which path executed |
| `aiv_trace` | A particular expression evaluated and produced a result shape | Its value, the business reason or a stored change |
| `aiv_once` | A local owner reported an operation, outcome and write flag | Durability after a VM restart |
| `transaction` | The ledger host returned an outcome, status and elapsed time | Whether the caller received the reply |
| `audit --deep` | The selected ledger passed the current history checks | Whether a rule was correct, a complete history was retained or a recipient was reached |
| Dispatch report | Work observed during a scan and worker activity | An external consumer's final outcome |

For [distributed documents](shards.md), omit `AIV_SHARD` and supply every restricted connection to audit the cluster. With `--active` the Kit brackets the scans with directory and grant checks. Each history has its own observation time. Cluster `evidence` requires all primaries even if a local selector is present. It reports the primary count and total verified rows without disclosing names. The [split procedure](repartition.md) exposes `split_fenced` in the retired namespace's audit. A [page proof](indexes.md) establishes the stored revision. Check the full document or run `audit --deep` to authenticate the body.

## Separate a read from its HTTP result

On a [web resource](web.md), `AIV_TRACE=1` adds an `http` event with route category, status and duration in microseconds. The status describes the selected response. It cannot confirm delivery to the client. A successful transaction read can precede a missing record, a 400 input failure, a 422 application rejection or a 503 worker timeout. The [live fixture](../../tools/cli/tests/access_postgres/query.rs) checks that the next request can succeed and that neither event contains a key, credential, field value or URL. With concurrent clients, event order alone cannot pair a particular response and read.

## Inspect a changed decision

For a decision change, [pin a separate expectation](reference.md#authorize-one-exact-change). The W007 JSON diagnostic includes `details.missing`, `details.unexpected` and the first input in each category. Keep the reviewed file fixed during repair. Count unchanged mistakes separately by comparing to a complete reference.

## Trace one expression

Create a console project with `bin/aivk new traced`. In `traced/aiv.toml`, approve both imports and both effects.

```toml
imports = ["aiv/console", "aiv/observe"]
grants = ["Print", "Trace"]
```

Write this in `traced/src/main.aivl`. The entry calls a pure validator, observes its result, translates that result into a message and prints it.

```aiv
main!Print,Trace = 0 |> validate trace render print

validate count =
  count < 1 -> Error("empty")
  _ -> Ok(count)

render result = case result
  Ok(_) -> "accepted"
  Error(_) -> "rejected"
```

These commands need no database.

```sh
bin/aivk inspect traced --json
bin/aivk describe main.main traced --json
bin/aivk run traced
AIV_TRACE=1 bin/aivk run traced
```

Both runs print `rejected` on standard output. With tracing enabled, standard error also receives one JSON line.

```json
{"event":"aiv_trace","site":"main.main@33","shape":"error"}
```

- `trace(value)` evaluates its argument once and returns the same typed value. The [runtime](../../runtime/beam/aiv_rt.erl) reports `ok`, `error` or `value`. Neither the payload nor an error message appears in this event.
- `Error("empty")` constructs an error value. It emits no event by itself. `print(s)` prints the supplied String verbatim and returns it. Never use printing to inspect a protected field.
- The manifest grants `Trace` and `Print` and approves their imports. Turning tracing off leaves the compiler's effect checks in force. [Tests](../../tools/cli/tests/rules.rs) check that a trace evaluates once and shows only the place and the shape.

The compiler assigns `module.function@byte_offset` at the word `trace`. Keep the matching source revision with a capture. Moving earlier code can change that offset. Each execution of the same expression shares the site.

## Distinguish a write from a retry

```sh
AIV_TRACE=1 bin/aivk run examples/intent
bin/aivk protocol examples/protocol --json
```

The first command produces four `aiv_once` records for `chapters`. The [local observer tests](../../tools/cli/tests/intent.rs) check this sequence and exercise concurrent callers and owner loss.

| Operation | Outcome | Wrote |
|---|---|---|
| stage | applied | true |
| commit | applied | true |
| commit | replayed | false |
| confirm | confirmed | false |

Only one commit wrote a publication. The other write staged the draft. The second command lists both commit and cancellation sites in a [different checked operation](protocol.md). It executes neither branch.

For these two traced examples, the trace of one expression emitted 60 bytes and the local store emitted 393 bytes on standard error including line endings. With `AIV_TRACE` unset both emitted zero diagnostic bytes. Their ordinary output was unchanged. These observations measure output volume only.

## Observe a hosted transaction

A pure vote can return `{"commit":true}` without touching persistent state. For instance, `bin/aivk run examples/booking` reads proposed decisions from stdin. A durable transaction event comes from the [ledger host](../../packages/server/ledger.hrl) after its handler returns. In a configured PostgreSQL deployment, `aivk serve` forwards `AIV_TRACE`. The Kit omits that variable for guarded and protected `run --postgres` pipes. The [protected contact reader](../../runtime/beam/privacy.erl) also clears it.

A `transaction` event has four fields, `event`, `status`, `outcome` and `duration_us`. The monotonic timer covers host handling through the driver response. It excludes delivery of the reply and tracing output. In the [PostgreSQL test](../../tools/cli/tests/native_host.rs), `commit`, `replay`, `reject`, `read` and `stale` all returned status 200. Count outcomes separately. The [guarded host](../../packages/server/access.hrl) deliberately collapses several failures into `403 denied`. A malformed HTTP request can fail before the handler runs.

### Why a 403 cannot pass an acceptance test on its own

A guarded response hides the reason. Private `AIV_TRACE=1` events distinguish policy decisions (`denied`), a negative vote (`reject`), malformed input or a failed record decoder (`invalid`), a different activated file (`stale_directory`) and failures such as a missing file, database error or vote timeout (`unavailable`). Status stays 403. No field, bearer, actor, request ID, key or reason text is emitted. Keep traces in the trusted operator environment.

The [test](../../tools/cli/tests/access_postgres.rs) sends the same forbidden request twice, once while the identity file is missing. Both clients see the same reply. Only the first private outcome establishes a denial. An evaluator must also observe no durable change. With one request in flight, require one matching host event. Missing evidence, a stale host, an unknown commit outcome or a transport failure makes that experiment inconclusive. The event has no correlation ID for concurrent clients. Compare the whole concurrent group against the durable ledger instead.

## Reconcile a disputed publication

1. Preserve the approved rule, deployed build, observation window and authorized request reference outside the agent's editable workspace. Compare expected permissions with the [access contract](access.md). A current grant alone cannot reconstruct past membership.
2. After an uncertain reply, recover the original receipt under the same authorized actor and request identity. Check the target, version and published value through an independently authorized reader. Confirm that retry added no revision. The [access tests](../../tools/cli/tests/access_postgres.rs) compare replies with actual database state.
3. Compare `storage.sql_plaintext` in `inspect --json` and `audit --json`. This lists fields the contract allows in plaintext. `storage.visible` still lists visible ledger metadata. A catalog check leaves `history_rows` null. A [deep audit](storage.md) authenticates frames, checks revision continuity and recomputes selected projections.
4. Reconcile eligible publications with [local inbox markers](dispatch.md). Review backlog, pending and active jobs, exhausted attempts and cancellations. Counters can change during a scan. A successful dispatch command can leave work outstanding. Require evidence from the receiving system before claiming external delivery.

If these observations disagree or a required source is missing, report the outcome as unresolved. Keep the original evidence for investigation. Missing traces cannot establish that an operation never ran.

## Keep diagnostics within their audience

```sh
bin/aivk check examples/rejected --json
bin/aivk teach --error E201
```

The first command intentionally exits unsuccessfully with `E201`. The diagnostic identifies the path `main.main → main.remember → aiv/store.put`. The second explains the obligation without reading application code. [Human diagnostics](../../tools/cli/src/main.rs) can include an entire source line. JSON omits that excerpt but can still reveal paths, names and message text. Restrict access to both. Keep credentials, raw requests, private replies and bearer tokens out of prompts and shared logs.

Runtime events omit request identifiers, so concurrent attempts cannot be paired reliably by log order. Site names, resource names, timing, event counts and result shapes may reveal behavior. The logging paths tolerate write errors but provide no durable collector, loss counter or bounded export latency. Measure tail latency, memory and missing events with tracing on and off under the same workload before relying on it in production.
