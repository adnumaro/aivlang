# Earlier baselines

These observations belong to the indicated builds. See [the current trials](evidence.md) and [version history](../../CHANGELOG.md) before comparing measurements. Test counts include inherited coverage where indicated.

## Historical service measurement · dev.12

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

These numbers include the client, network, VM and database. They cannot establish a language speed advantage. Use the matching dev.12 revision to reproduce these historical numbers.

## Author trials and decision · dev.12

For dev.12 we ran 39 fresh GPT-5.6 Luna xhigh contexts. Each author saw only their assigned brief by instruction. Authors wrote a prediction and one replacement without compiler feedback. The [sorter](https://github.com/adnumaro/aivlang/blob/v0.3.0-dev.3/bench/discovery/protocol.txt) used a new fixture with 32,768 frames. A [second task](https://github.com/adnumaro/aivlang/blob/v0.3.0-dev.3/bench/absence/protocol.txt) used 11,200 frames and an already exposed requirement. We hashed both Aiv evaluators before the initial responses and kept their bodies outside the working tree until the initial submissions were collected. This is procedural separation. The authors shared a machine, the evaluators have no independent owner and the follow-ups used exposed tasks. The benchmark cannot establish general performance or a causal effect from three trials.

The [replay](https://github.com/adnumaro/aivlang/blob/v0.3.0-dev.3/tools/cli/tests/discovery_trials.rs) runs the Aiv cases, compares all responses, verifies prompt inputs and invokes stock Go or checked Gleam on the same JSON frames. Visible tokens include brief, query spelling if needed, prediction and code. Per delivery counts all attempted text divided by passing replacements. The prediction is scored separately. Hidden reasoning, orchestration, execution, setup, library implementation, teaching outside the brief and billing are excluded. There is no provider invoice.

| Sorter · three attempts each | Correct edits | Correct prior predictions | Visible tokens per attempt | Tokens per delivered edit |
|---|---|---|---|---|
| Aiv without inventory | 1 | 0 | 527.7 | 1,583 |
| Aiv type query | 2 | 1 | 503.7 | 755.5 |
| Aiv full inventory | 3 | 0 | 770.0 | 770 |
| Checked Gleam without helpers | 0 | 0 | 638.0 | Undefined |
| Go without helpers | 3 | 1 | 527.3 | 527.3 |
| Checked Gleam with helpers | 3 | 0 | 600.3 | 600.3 |
| Go with helpers | 3 | 0 | 487.3 | 487.3 |

[All sorter observations](https://github.com/adnumaro/aivlang/blob/v0.3.0-dev.3/bench/discovery/results.json) include every failed draft. The last two controls repeated the original problem after the first results, with equivalent prewritten measurements. The original, hidden Gleam helper had invalid parentheses. The harness corrects that grouping to braces before evaluation and aborts on a broken helper. All prompts and authored answers are unchanged. The controls receive the matching signatures directly. This checks how much a prewritten helper library matters. It cannot isolate syntax or compare database implementations.

In the [absent-helper task](https://github.com/adnumaro/aivlang/blob/v0.3.0-dev.3/bench/absence/results.json) both groups delivered one of three. Four programs invented `abs` even though two of those authors saw an explicit negative query. All six predicted current behavior correctly. The extra inventory raised tokens per delivered edit from 1,308 to 1,356. A negative query alone is insufficient.

The three sigil sessions above and [nine domain-error sessions](https://github.com/adnumaro/aivlang/blob/v0.3.0-dev.3/bench/errors/protocol.txt) complete the 39 contexts. All nine username edits passed the [Aiv probe](https://github.com/adnumaro/aivlang/blob/v0.3.0-dev.3/bench/errors/probe.aivl). The three labelled sigil edits used 116 code tokens each, direct Error construction with labels used 110, and positional sigils used 96. Median total visible costs were 308, 299 and 273. Prior behavior predictions were correct in zero, one and two sessions respectively. The positional group was a follow-up. All authors received a worked example. Most wrong predictions described the requested future behavior. In future, collect the prediction before revealing the requested change.

## Storage measurements · dev.13

On this machine AES had the lower median cost for an isolated frame at every measured size. For small HTTP reads, removing round trips mattered more than that cost. For repeated submissions, both encrypted variants lost throughput at eight clients. We prefer AES for the example and keep the algorithm a mandatory deployment choice.

### End-to-end HTTP

[All final observations](../../bench/postgres/combined.json) compare dev.12 at `5f25510` with two dev.13 builds of the same typed integer service. Each used the same PostgreSQL 19 Docker instance, Postgrex 0.23.1, four pool connections, OTP 29, two schedulers and two async threads. Each of six rounds used a different order of the three variants. Each variant completed 32 warmup writes and 512 requests per cell with fresh loopback connections. Replies and a final count of 1,056 commits were checked for every run. No product database was involved.

Each cell shows median requests per second / median of the per-round p95 latencies in milliseconds. Percentages compare throughput with the dev.12 median for that operation. This series includes 55,296 measured requests.

| Clients | Operation | dev.12 plaintext | AES-256-GCM | ChaCha20-Poly1305 |
|---|---|---|---|---|
| 1 | commit | 280.5 / 5.38 | 281.5 / 5.04 (+0.4%) | 294.5 / 4.99 (+5%) |
| 1 | replay | 584.5 / 2.78 | 554.0 / 2.75 (-5.2%) | 608.5 / 2.70 (+4.1%) |
| 1 | read | 1,135.0 / 1.54 | 1,993.5 / 0.76 (+75.6%) | 1,996.0 / 0.82 (+75.9%) |
| 8 | commit | 847.0 / 12.00 | 947.0 / 10.72 (+11.8%) | 949.5 / 10.42 (+12.1%) |
| 8 | replay | 2,027.5 / 5.11 | 1,925.0 / 5.33 (-5.1%) | 1,768.5 / 5.71 (-12.8%) |
| 8 | read | 4,057.5 / 2.71 | 8,830.5 / 1.35 (+117.6%) | 7,784.5 / 1.55 (+91.9%) |

In the [first six rounds](../../bench/postgres/separate.json), eight-client read throughput dropped from 3,892.5 to 2,035.5 with AES and 1,967.5 with ChaCha. The [first implementation](../../bench/postgres/separate.patch) checked the binding separately inside a transaction. The new single-statement read beat the reference in all six final rounds for each cipher at each concurrency. The write path also combines two advisory lock calls. The comparison measures the full system, including changed SQL, policies, driver, runtime, client and background work. The initial series overlapped other work. Each series has its own control. The small commit gains varied across rounds. These medians provide neither a causal estimate of encryption alone nor a general performance claim.

### In-memory storage cost

The [frame test](../../bench/postgres/frame.escript) calls the same [seal and open functions](../../packages/server/seal.hrl) as the service. It compares one encode and decode cycle, including random nonce generation, keyed indexes, metadata checks, identical JSON decoding and exact payload verification. The reference uses the prior CRC check, which offers no confidentiality. The trial excludes ingress validation, SQL, network and key setup. Six [balanced orders](../../bench/postgres/frame.json) ran on one scheduler with a repeated synthetic payload. Each cell gives the median of the six mean times in microseconds.

| Frame | CRC | AES | ChaCha |
|---|---|---|---|
| 1 KiB | 2.07 | 10.41 | 11.76 |
| 64 KiB | 61.20 | 97.41 | 152.92 |
| 512 KiB | 610.19 | 711.75 | 1,186.87 |

### Migration and verification

In [three final runs](../../bench/postgres/migration.json), each history contained 1,024 revisions with 1 KiB values. The AES to ChaCha rewrite took 1.389–1.446 seconds, median **1.394 s**. Deep verification took 1.152–1.193 seconds, median **1.186 s**. These measurements include CLI startup, compilation and verification. Every old receipt replayed and the row count remained unchanged. The earlier series before process environment isolation is retained separately. The test only covers one small history.

The complete envelopes occupied 1,104,724 bytes in plaintext and 1,133,396 bytes encrypted, exactly 28 additional bytes per frame. The two 32-byte lookup values replace the earlier variable-length identifiers. These totals exclude revision columns, database indexes, page layout, compression, transaction logs and backups. Plan production capacity from measured database sizes and rewrite pressure.

See the [reproduction procedure](../../bench/README.md) for all runs. The benchmark requires a disposable database with role creation privileges. Do not extrapolate these timings to online rotation, large histories, KMS access or a production network.

## Historical role experiment · dev.12

This earlier tenant experiment used a separate SQL fixture. The current service uses one login per namespace. Tenant-specific publication functions and independent end-user checks remain research topics. A generator mistake could affect both the database and application checks. Use an independently owned access matrix.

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

A database that cannot decrypt a document cannot verify its private business fields. A compiler should reject a request for independent database enforcement when it lacks a safe representation. Never publish a projection implicitly. A compromised service can still misuse privileges or leak data that it may legitimately decrypt. A database administrator can still change access rules, destroy rows or restore old data. Keep decryption authority, audit evidence and tested recovery copies independently protected. Dev.14 tests protected self reads, replay and unexpected grants. Cross-tenant membership and authenticated HTTP pool reuse remain open.

## Release verification

The dev.14 workspace passed 4,053 tests. The Kit and transition packages account for 350. The core and supporting crates account for 3,703, including inherited tests. We also ran the four checks skipped by default, covering the saved author replay, HTTP, migration and the new protected pipe measurement. A separate `just postgres-restore` run restored an ordinary booking history into a second database. Missing and incorrect keys failed. The original key recovered the record and retry receipt with exactly one stored revision. No fresh model trials or private application ports were used for this release. The new evidence concerns storage layout and controlled release of one protected type.

The dev.13 workspace run passed 4,037 tests with zero failures. The Kit and transition packages account for 334. The compiler core and supporting crates account for 3,703, including inherited tests. We ran the three checks skipped by default separately. The saved author trials passed their replay checks, all 36 PostgreSQL HTTP runs verified the expected commit counts and both sets of migration measurements verified every receipt. A replay checks the recorded outcomes, including failed submissions. No new author sessions were used for this release. The logical restore, environment isolation, formatter, Clippy and interactive guide checks also passed.

In dev.13 a separate private publication trial with a restricted login, AES and a temporary PostgreSQL 19 cluster matched all 61 expected HTTP replies on loopback. Forty-eight concurrent submissions of one draft created a single revision. Publication created the second revision. Both receipts and the final record survived a forced process kill. Deep audit verified both revisions. This exercise covers one workflow. The private application and its fixtures are outside this repository.
