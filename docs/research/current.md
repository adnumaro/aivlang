# Aiv today

**0.2.0-dev.12 · Edition 3 · 19 December 2026**

Aiv is an experimental language for software written by an agent from product requirements. The goal is to deliver correct changes at lower total cost while preserving explicit authority. The compiler now derives a runnable PostgreSQL transaction service from a checked signature. A model can ask for usable functions without reading the whole application. The earlier product book is preserved as a dated research archive. Its setup instructions, source counts and service comparisons are retired.

## Start here

1. Read the [human setup guide](../../README.md). Run `just build`, then `bin/aivk run examples/approval`. Aiv has its own compiler in this repository. It uses a Rust implementation and emits BEAM executables through Erlang/OTP.
2. Keep the approved domain, manifest, allowed effects and acceptance cases outside the implementation assignment. An agent who can rewrite its evaluator or widen the manifest can defeat that process.
3. Read one checked operation with `aivk describe`. Ask for calls with `aivk discover`. Use `aivk teach` only for missing syntax. Apply a scoped body with `aivk fill`. Check the resulting behavior against a separate expectation.
4. For a service, install the locked driver with `just driver` and source `runtime/postgres/env` in the repository root. Supply a loopback `AIV_DATABASE_URL` for a disposable database. See [the executable example](../../examples/booking/src/reserve.aivl).

```diagram
Product owner | Defines outcomes, authority, state and acceptance cases
Aiv agent | Edits a bounded operation using checked call signatures
Aiv compiler | Checks syntax, imports, nominal types, transitive effects and record layout
BEAM service | Decodes a proposed write and calls a pure Aiv operation
PostgreSQL | Stores the submitted frame and revision atomically
Separate observer | Compares responses, final state and receipts after restart
```

## What the agent writes

The last expression determines the return type. A function ending in a print returns Nil. Named arguments can be inferred from approved `[inputs]` or annotated in a header. A typed transaction uses one public record type for the proposal and any existing state.

```aiv
main key:String next:domain.Reservation prior:Result(domain.Reservation,Nil) =
  let allowed = case prior
    Error(Nil) -> next.stage == domain.Held
    Ok(old) -> old.stage == domain.Held && old.items == next.items && next.stage != domain.Held
  key == "" || next.items == [] || !valid(next.items) -> tx.Reject("bad_items")
  !allowed -> tx.Reject("bad_transition")
  _ -> tx.Commit
```

[Domain definitions](../../examples/booking/src/domain.aivl) supply the record and enum names. The [schema pass](../../src/typed_vote.rs) accepts public closed records, fieldless enums, lists, String, Int, Bool and nullable fields represented by Result(T, Nil). It rejects opaque, recursive, overly large, open or ambiguous layouts. Missing keys, extra keys, unknown tags and wrong numeric kinds fail before the business function runs. A nullable key must still be present. Unknown or invalid records yield `invalid_record`. A mismatched nominal prior produces D004 at compilation even if both types have identical fields. [Executable checks](../../tests/typed_records.rs) cover the boundary.

No application SQL, JSON field traversal or exception handling is required for this entry. The runtime can persist only the original proposal. This narrows the risk of modifying state accidentally. A malicious or mistaken voter can still accept an invalid business proposal. A record definition cannot infer who may propose it.

## Discover calls by type

```sh
bin/aivk discover reserve.main examples/booking --from next.items --to Bool
bin/aivk discover main.route bench/discovery/project --args crate --to Int
bin/aivk discover main.assess bench/absence/project --args Int --to Int
bin/aivk teach --discover
```

The first query returns `valid(List(domain.Item))->Bool`. The next returns five authorized measurements. The last prints `none`. A miss means there is no compatible direct call in this checked scope. It says nothing about dependencies that have not been approved. A typo in the selector returns D003. Use `--args` for all inputs in order, `--from` for any position, `--name` for one spelling, `--all` for the full authorized inventory and `--json` for a machine response.

[Discovery](../../src/discover.rs) matches nominal identities, shared type variables, qualified imports, the caller's effect ceiling, call allowlists and possible import cycles. Its [type matcher](../../src/discover/typed.rs) cannot specialize a caller's unconstrained generic. Private functions in another module, generated trace sites and functions requiring callbacks stay hidden. The operation must already check. The tool does not invent an implementation, repair a broken project or prove that a dimension is a girth. Replacing girth with span passes the type checker and fails 388 behavioral cases.

## One letter per sigil

```aiv
main!Print,Trace = ~p(render(~t(validate(0))))

validate count =
  count < 1 -> ~e"empty"
  _ -> Ok(count)
```

The excerpt uses [render](../../examples/sigils/src/main.aivl). `~p"Hello $name!"` prints an interpolated String. `~p(expr)` takes a String. Both need Print. `~t(expr)` needs Trace, evaluates once and preserves the exact type and value. `~e"empty"` constructs Error with a literal code. `~e(reason)` preserves the error payload type. It never writes a log or aborts the process. Long names are rejected with P005 and a precise replacement. String contents remain untouched. Existing source offsets change when an author shortens a name. Regenerate any site map tied to the old revision.

The [same module](../../tests/sigils.rs) fell from 199 to 187 UTF-8 bytes. Both forms use 57 o200k_base tokens. The two-letter print candidate also used 57. Three fresh GPT-5.6 Luna xhigh sessions read [only the new task](../../bench/sigils/short.brief.txt) and predicted the current output correctly. All three kept the entry, passed ten inputs and preserved the trace. All returned identical programs. Each delivery used 156 prompt tokens, 68 source tokens and five prediction tokens. This supports readability in this context. It provides no evidence of a token saving.

## Persistence and failure

```diagram
Trusted local client | POST a stable id, key, expected version and exact value
Postgrex pool | Start a transaction on one of four connections
Transaction locks | Lock the request id and then the record key
Existing receipt | Replay an identical request or refuse conflicting reuse
Current state | Check the revision and decode the old and proposed records
Aiv vote | Commit the proposal or reject it without a write
Durable acknowledgement | Return the receipt only after PostgreSQL commits
```

The [BEAM adapter](../../runtime/postgres.hrl) calls [Postgrex](https://hexdocs.pm/postgrex/0.23.1/Postgrex.html) directly. [DBConnection](https://hexdocs.pm/db_connection/DBConnection.html) owns the pool. Repeated static statements use bound parameters and a per-connection cache. [Transaction-level advisory locks](https://www.postgresql.org/docs/current/explicit-locking.html) coordinate separate BEAM processes. Separate lock classes prevent reversing the acquisition order. A hash collision can delay unrelated work. Full keys and database uniqueness decide identity. The receipt is derived from the same immutable log record as the revision. Rejected requests do not reserve an id. After an ambiguous disconnect, retry the same envelope with the same id.

The first startup binds a namespace to its nominal wire shape. An incompatible schema cannot reopen it. The shape does not authenticate code or detect changed business intent. The append-only log stores original frames. It has no compaction or schema migration procedure. This is a trusted loopback service with single-record writes, unauthenticated reads and no failover test. The separate [read-plan adapter](../../src/infra/native/mod.rs) uses Rust and PostgreSQL for public read plans. Custom endpoint dispatch is outside that adapter. The local file journal remains available for crash tests. The volatile chapter store remains an independent example.

With `AIV_TRACE=1` the [host](../../runtime/ledger.hrl) emits one post-transaction outcome, HTTP status and duration in microseconds on stderr, omitting ids, keys, values and rejection text. The [host suite](../../tests/native_host.rs) runs two packaged processes, 48 identical requests and 12 contenders, a stuck vote, rollbacks, an unavailable database and real process termination on both sides of persistence. One committed write survives the 48 duplicates. A separate connection inspects the database. A deferred constraint trigger forced COMMIT to fail after INSERT. The service returned 503, a separate connection found no row and a retry on another process committed one row. Both processes subsequently returned the same receipt. A process kill does not model power loss or loss of the server.

## Measured service cost

[Three local rounds](../../bench/postgres/http.json) used PostgreSQL 19.0 in Docker, Postgrex 0.23.1, OTP 29, two BEAM schedulers, four connections and a single typed integer record. Each round warms 32 writes then tests 512 requests per cell with a new loopback HTTP connection per request. Unique keys avoid contention. After each round the database must contain exactly 1,056 commits including warmup. These are medians across the three rounds. Latencies are medians of the per-round p95 values.

| Clients | Operation | Requests/s | p95 ms |
|---|---|---|---|
| 1 | Commit | 403 | 3.40 |
| 1 | Replay | 788 | 1.75 |
| 1 | Read | 1,495 | 0.96 |
| 8 | Commit | 845 | 11.54 |
| 8 | Replay | 2,022 | 4.73 |
| 8 | Read | 3,937 | 2.58 |

The [initial run](../../bench/postgres/http-0.22.4.json) used Postgrex 0.22.4. Hex reported advisories on three packages. We upgraded Postgrex, DBConnection and Decimal, ran `mix hex.audit` with no listed advisories and repeated all three rounds. Background load was uncontrolled. The difference between runs cannot be attributed to the upgrade.

These numbers include the client, network, VM and database. They cannot establish a language speed advantage. Run `just postgres-bench` with an explicit `AIV_TEST_DATABASE_URL`. The benchmark writes new test namespaces.

## Domain errors and positional construction

[The checked example](../../examples/errors/src/main.aivl) returns `Result(String, domain.SignupError)`. The [domain](../../examples/errors/src/domain.aivl) defines a closed union. A handler must cover both error variants and success. This lets a caller translate the domain value into a user-facing message. Library code can use a record or another concrete payload in exactly the same way.

```aiv
username name =
  name == "" -> ~e(domain.Missing)
  name == "admin" -> ~e(domain.Error("Username","reserved"))
  _ -> Ok(name)
```

Keep the labels on the declaration. Write the values in declaration order. Run `aivk discover main.username --name domain.Error` in the example project to get exactly `domain.Error(field:String,reason:String)->domain.SignupError`. The query also checks visible aliases, generic arguments and opaque boundaries. No new constructor grammar is required. `aivk teach --payload` gives a short local variant example. `aivk teach --constructor` shows a qualified call.

| Candidate | o200k_base | cl100k_base | Decision |
|---|---|---|---|
| `~e(domain.Error(field: "Username", reason: "reserved"))` | 14 | 14 | Legal when labels improve clarity |
| `~e(domain.Error("Username", "reserved"))` | 10 | 10 | Legal |
| `~e(domain.Error("Username","reserved"))` | 9 | 9 | Preferred sigil spelling for this example |
| `~e(domain.Error "Username" "reserved")` | 10 | 10 | Rejected, P003 |
| `Error(domain.Error("Username","reserved"))` | 8 | 8 | Ordinary Result constructor |
| `~e(domain.Reserved)` | 6 | 6 | Requires a corresponding dedicated variant |

The [counter](../../tests/error_forms.rs) also measures the proposed annotations and throw forms. `~e::CustomError"missing"` uses eight tokens and `~e(CustomError("missing"))` uses seven with o200k_base. `throw CustomError "missing"` would use six. Unwinding would change control flow, introduce a failure path across callers and require new effect, handler and recovery rules. The value form preserves ordinary composition. A branch can end in an error or pass it to another function. Abort remains a separate capability.

The [new T004 check](../../src/effects.rs) rejects intermediate discarded Result expressions, underscore discards and unused direct Result bindings, including shadowed bindings and unused `as` aliases. Using either name of one binding satisfies the check. `{ ~e"missing" 42 }` used to return 42. A final Result, a match and an explicit handler are valid. Authorization diagnostics retain priority. The check cannot prove the handler made the right decision, prevent wrapping a Result in an ignored container, or force an external caller to inspect the returned value.

Arity and distinct argument types are checked. Swapping two String values still type checks. [A negative example](../../tests/error_values.rs) displays the swapped result. For consequential fields, use different nominal types or a closed variant per reason. For stable product labels, prefer a variant over a free-form reason string. A lookup itself costs ten tokens for the command and thirteen for this answer. At five tokens saved per construction, a fresh lookup recovers its visible cost after five uses. If the definition is already in scope, no extra query is needed.

## Author trials and decision

We ran 39 fresh GPT-5.6 Luna xhigh contexts. Each author saw only their assigned brief by instruction. Authors wrote a prediction and one replacement without compiler feedback. The [sorter](../../bench/discovery/protocol.txt) used a new fixture with 32,768 frames. A [second task](../../bench/absence/protocol.txt) used 11,200 frames and an already exposed requirement. We hashed both Aiv evaluators before the initial responses and kept their bodies outside the working tree until the initial submissions were collected. This is procedural separation. The authors shared a machine, the evaluators have no independent owner and the follow-ups used exposed tasks. The benchmark cannot establish general performance or a causal effect from three trials.

The [replay](../../tests/discovery_trials.rs) runs the Aiv cases, compares all responses, verifies prompt inputs and invokes stock Go or checked Gleam on the same JSON frames. Visible tokens include brief, query spelling if needed, prediction and code. Per delivery counts all attempted text divided by passing replacements. The prediction is scored separately. Hidden reasoning, orchestration, execution, setup, library implementation, teaching outside the brief and billing are excluded. There is no provider invoice.

| Sorter · three attempts each | Correct edits | Correct prior predictions | Visible tokens per attempt | Tokens per delivered edit |
|---|---|---|---|---|
| Aiv without inventory | 1 | 0 | 527.7 | 1,583 |
| Aiv type query | 2 | 1 | 503.7 | 755.5 |
| Aiv full inventory | 3 | 0 | 770.0 | 770 |
| Checked Gleam without helpers | 0 | 0 | 638.0 | Undefined |
| Go without helpers | 3 | 1 | 527.3 | 527.3 |
| Checked Gleam with helpers | 3 | 0 | 600.3 | 600.3 |
| Go with helpers | 3 | 0 | 487.3 | 487.3 |

[All sorter observations](../../bench/discovery/results.json) include every failed draft. The last two controls repeated the original problem after the first results, with equivalent prewritten measurements. The original, hidden Gleam helper had invalid parentheses. The harness corrects that grouping to braces before evaluation and aborts on a broken helper. All prompts and authored answers are unchanged. The controls receive the matching signatures directly. This checks how much a prewritten helper library matters. It cannot isolate syntax or compare database implementations.

In the [absent-helper task](../../bench/absence/results.json) both groups delivered one of three. Four programs invented `abs` even though two of those authors saw an explicit negative query. All six predicted current behavior correctly. The extra inventory raised tokens per delivered edit from 1,308 to 1,356. A negative query alone is insufficient.

The three sigil sessions above and [nine domain-error sessions](../../bench/errors/protocol.txt) complete the 39 contexts. All nine username edits passed the [Aiv probe](../../bench/errors/probe.aivl). The three labelled sigil edits used 116 code tokens each, direct Error construction with labels used 110, and positional sigils used 96. Median total visible costs were 308, 299 and 273. Prior behavior predictions were correct in zero, one and two sessions respectively. The positional group was a follow-up. All authors received a worked example. Most wrong predictions described the requested future behavior. In future, collect the prediction before revealing the requested change.

## Research proposal · private storage by default

**Proposed only.** The current ledger stores the original command bytes. A binary column and a CRC do not provide confidentiality. The database sees the request identifier, entity key, namespace, shape, revision and complete frame. The read adapter uses SQL predicates, ordering, counts and joins. Reads currently trust the local client. This preview must not be used for sensitive data.

Make database visibility an explicit part of an approved storage contract. Domain operations keep their existing types. Newly added fields are sealed by default. A request to find a record by email grants at most an equality lookup, never automatic visibility of the value. Granting access to a field for sorting is a separate product decision. An agent restricted to editing an operation cannot broaden the storage policy. The compiler should print a reviewable diff of exposed fields and metadata, including indexes, event history and read models.

| Approved access | What the database can observe | Intended enforcement |
|---|---|---|
| Store and fetch | Ciphertext, size and access patterns | Seal the private document before binding SQL parameters |
| Exact lookup | A scoped equality index and repetition patterns | Require an explicit grant and validate matches in the authorized runtime |
| Database-visible field | The selected plaintext projection | Require a documented exception, even for an index |
| Credential verification | A password verifier | Never retain a recoverable login password |

A public title may need a database-visible projection for prefix search. A draft can stay sealed until a publication operation explicitly releases the title. Unpublishing does not erase older projections, logs or backups. If a query requires an undeclared projection, fail compilation. Filtering a page after decryption would give incorrect totals. Never silently fetch the entire table or widen a grant.

The initial experiment should seal a complete immutable frame with a maintained [authenticated encryption library](https://developers.google.com/tink/aead) in the trusted service. Bind its tenant, stream, opaque identity, revision and format to the authenticated context. Persist only approved lookup material and routing metadata. Record identifiers can themselves contain personal data. Avoid sending raw business keys to PostgreSQL, including in advisory lock parameters. Keep key management outside PostgreSQL with [envelope encryption](https://cloud.google.com/kms/docs/envelope-encryption). Maintain transport, disk and backup protection as separate controls. [Server-side decryption](https://www.postgresql.org/docs/current/encryption-options.html) exposes values to the database server. [Deterministic encryption](https://developers.google.com/tink/deterministic-aead) exposes repeated values. Neither a sealed frame nor an index authorizes a caller or protects a compromised service holding decryption rights.

An authenticated caller must be scoped to the correct tenant before lookup or decryption. Keep trace output free of private fields. If the key service is unavailable, fail closed with no write and no plaintext fallback. Compare authenticated decoded requests using the current replay semantics. Randomized ciphertext is unsuitable as an idempotency key. Retain the ability to read old receipts across rotation. Permanent erasure requires a policy for expired receipts and blocked request ids.

The acceptance exercise should lose a commit response, rotate keys, restart a second service and retry with reordered fields. Require the same receipt and a single write. Change one value and require a conflict. Test missing keys, changed context, failed authorization, a restored backup and interrupted migration. Inspect database dumps, query parameters, projections and traces for a known marker. Measure storage, throughput, p95, cold and warm key access and visible authoring tokens against the current service. None of these encryption checks has run in dev.12.

## Research result · enforce the same policy in two places

**Experiment, separate from the shipped runtime.** The current [PostgreSQL adapter](../../runtime/postgres.hrl) creates tables on startup. It assumes a trusted loopback service and does not install tenant policies. In the proposed design the compiler derives an application check and a database migration from one approved contract. Rule changes require review of both outputs. A generator bug could affect both outputs. Independent tests should use a separate expected access matrix.

```diagram
Approved contract | Defines actors, scope, permitted transitions and database visibility
Aiv compiler | Checks authority and reports which rules each layer can enforce
Deployment role | Applies reviewed tables, grants, policies and narrow functions
Service role | Runs approved operations without schema ownership or migration rights
PostgreSQL | Enforces row access, transitions on visible data and atomic constraints
Independent checks | Compare expected access through the service and direct SQL
```

A separate [transactional fixture](../../bench/postgres/policy.sql) ran on PostgreSQL 19.0 with three synthetic rows and four temporary roles. It uses role-specific [row security policies](https://www.postgresql.org/docs/current/ddl-rowsecurity.html). An untrusted session setting could not change the authorized tenant. The test switched roles in one administrative session. It did not test authentication or pool isolation.

| Acting role | Observed result |
|---|---|
| Service A | Saw one row. Direct UPDATE and TRUNCATE failed. A publishing function changed its draft once. Another tenant's id and the repeated call changed nothing. |
| Reader B | Saw its two unchanged drafts and could not call the function. |
| Ordinary table owner | Saw no rows with FORCE RLS and no matching policy. The owner still has DDL authority. |
| Bootstrap administrator | Saw all three rows and exactly one published record. |

The fixture rolled back. The cluster retained no probe roles or schema. Reproduce in a fresh disposable cluster as its bootstrap administrator with `psql -X -v ON_ERROR_STOP=1 -f bench/postgres/policy.sql`. No setup privileges belong to the production service. This per-tenant role experiment is a reference for correctness. It does not settle the deployment model for a large tenant count.

Use [grants](https://www.postgresql.org/docs/current/ddl-priv.html) and constraints before procedural code. Include tenant identity in scoped uniqueness and references. Prefer invoker rights. The fixture uses a [definer function](https://www.postgresql.org/docs/current/sql-createfunction.html) owned by a non-login role limited to one tenant and one column, with a fixed trusted search path and no public execution. Use triggers sparingly for transaction-bound invariants that constraints and explicit operations cannot express. Keep external effects out of triggers. Recheck the installed catalog against the approved plan after deployment and reject excessive privileges.

A database that cannot decrypt a document cannot verify its private business fields. A compiler should reject a request for independent database enforcement when it lacks a safe representation. Never publish a projection implicitly. A compromised service can still misuse privileges or leak data that it may legitimately decrypt. A database administrator can still change access rules, destroy rows or restore old data. Keep decryption authority, audit evidence and tested recovery copies independently protected. Next tests should cover authenticated identity, reused pooled connections, private record replay and drift between migrations and deployed grants.

## Release verification

The dev.12 workspace run passed 4,027 tests. The Kit and transition packages account for 324. The compiler core and supporting crates account for 3,703, including inherited tests. Both measurements skipped by the default command ran separately. The saved author trials passed their replay checks and three PostgreSQL benchmark runs verified the expected commit counts. A passing replay checks the recorded outcomes, including failed submissions.

A separate private publication trial matched all 61 expected HTTP replies on loopback. Forty-eight concurrent submissions of one draft created a single revision. Publication created the second revision. Both receipts and the final record survived a forced process kill. This exercise covers one workflow. The private application and its fixtures are outside this repository.

## Decision record and roadmap

The complexity the agent must understand should remain bounded by the contracts needed for the current edit. Derive a decision when the contract determines it unambiguously. Let the agent choose the domain implementation while the compiler constrains authority and verifies stated guarantees.

1. The repeated problems are invented dependencies, silently discarded failures and hand-written service boundaries.
2. Discovery filters authorized signatures. Typed votes bind exact writes. Neither establishes semantic correctness.
3. D003 fixes selectors, D004 explains an invalid service type, P005 shows a spelling repair and T004 directs the agent to handle the result.
4. Type layout, payload decoding, retry keys and atomic receipt construction are mechanical. The product owner still decides business outcomes, identity, replay scope and conflict policy.
5. Call discovery belongs in the Kit. The type checker supplies nominal identity. The runtime owns persistence. A library with a comparable checker remains a viable alternative.
6. Context narrowed and positional construction saved visible tokens. Aiv still lost on delivered sorter cost against both controls with helpers. The language has no demonstrated overall advantage.
7. The test suite checks observed effects and durable state. Further product evidence requires an independent evaluator, an inaccessible reference, a new requirement and provider usage accounting.
8. Keep the compact spelling and typed boundary. Reconsider them if new tasks show more mistakes or excessive maintenance cost. Avoid further grammar variants until a controlled trial identifies a concrete benefit.

**Next work.** Run a pre-change observation before the model sees the requested feature. Test digest-bound typed operation catalogs during editing. Measure cost across initial work, repair, deployment and changes. For services, prioritize authenticated reads and writes, verified schema migration, multi-record invariants and recovery tests on database failover. No full application migration or general language superiority is claimed.

Use `just bench-check` for saved model submissions and `just test` for the workspace with a disposable PostgreSQL instance. Rebuild the interactive source book with `just docs` and verify it with `just docs-check`. The [current tooling](../../justfile) supersedes every historical reproduction command.
