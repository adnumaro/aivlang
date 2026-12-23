# Typed infrastructure

**The compiler can now build a small persistent read service from Aiv and three declarations.** In a larger private backend, six contracts removed 4,458 application source tokens after counting the declarations themselves. The reusable tools added more code than this first service saved. The [seventh diagram](diagrams.md) shows where the compiler stops and the trusted host begins.

## Run a complete example

Build the Kit with `just build`. On POSIX, use Python 3 with SQLite. The standalone example uses the standard library. The test machine supplied SQLite 3.54 to the system Python. The larger service used Python 3.13, SQLite 3.50.4 and an extra hash library for compatibility. Refresh uses the SQLite table-list pragma and the projection engine uses JSON functions.

```sh
./bin/aivk inspect examples/notebook --json
./bin/aivk serve examples/notebook --state "$(mktemp -d)"
```

Append `/api/books` to the printed address. The response is a JSON array containing a journal, one Monday page and an empty reminder list. An unknown path returns 404. POST to the collection returns 405. A subsequent start with the same state directory preserves edits. The [integration test](../../tools/cli/tests/infra_http.rs) changes the title outside the server and checks the next response.

The [worker](../../examples/notebook/src/main.aivl) returns only `{"action":"list"}` or `{"action":"missing"}`. The [HTTP declaration](../../examples/notebook/infra/http.toml) binds the allowed action to a stored view.

```toml
mount = "/api"
database = "books.sqlite"

[public]
list = { view = "books", limit = 20 }
```

The [read declaration](../../examples/notebook/infra/reads.toml) chooses which fields can leave the database. It names the related rows and the order inside each collection. The [schema](../../examples/notebook/infra/storage.toml) supplies keys, nullability and initial data. Change the view to `"absent"` or the limit to `0` and Kit rejects the binding with I004. Exposing a real but confidential field still compiles. Keep an independent expected response that would reveal that mistake.

## What Kit checks and generates

An optional `infra/` folder holds a closed set of TOML files. Each contract has its own typed representation in the [Rust generator](../../tools/cli/src/infra.rs). Ordinary Aiv and policy-checked Gleam use the same generator. The contracts describe resources. Pure Aiv code retains the same types and authority it had before.

| Input | Derived code | Example rejection |
|---|---|---|
| [storage.toml](lab/storage-contract.md) | SQLite schema for a fresh database. Ordered columns, defaults, seeds, indexes and key actions | I001 if a required foreign key uses set-null deletion |
| [reads.toml](lab/read-contract.md) | Named projections, parameterized filters, conditional columns and batched child queries | I002 if a single-row join has no unique target |
| [maps.toml](lab/map-contract.md) | Ordered JSON field mappings, type checks and parameterized inserts for nested records | I003 if two fields bind the same column or a child points at the wrong parent |
| [http.toml](../../tools/cli/src/infra/http.rs) | Local transport, exact plan validation and adapter dispatch | I004 if a transaction entry is mounted as a reader, a view is unknown or two adapters own one action |
| [documents.toml](../../tools/cli/src/infra/documents.rs) | Document state, reference lists, guarded drafts, publication and withdrawal | I005 if two storage roles alias one column or the live value cannot be null |
| [refresh.toml](lab/refresh-contract.md) | An ordered replacement plan with optional stable identities and key remapping | I006 if an undeclared child would be affected or the stable column lacks uniqueness |

Unknown files and symbolic links in this directory fail with I000. Only the regular Finder metadata file is ignored. `check`, `inspect`, `check-gleam` and the ticket snapshot validate declarations. Changes to any declared input invalidate outstanding tickets. `generate` and `generate --gleam` emit only the bundle. `build` also emits the worker. Use `serve` for the standalone Aiv reader. Projects with custom adapters start their own trusted hosts.

The [bundle initializer](../../runtime/infra_init.py) checks the source file set, contract hashes and output hashes on import. Keep the declarations with the generated modules. Generation stages complete files under `build/`. A failed destination check preserves the old worker. A refused worker rename attempts to restore the prior bundle. Treat the build tree as disposable and trusted. The manifest is neither a signature nor a pin on a separately deployed worker. Do not edit the generated modules or update a running application in place. Process death between renames and concurrent deploys need a separate rollout protocol.

## Custom readers and writes

For a read adapter, replace `[public]` with named action sets. In this example the host binds a single function named `library`. The worker must emit exactly an action and the declared fields.

```toml
mount = "/api"
database = "books.sqlite"

[plans.library]
page = "limit:Positive offset:Natural filters:Pairs"
```

Use `routes.bind(root, {"library": dispatch}, base=origin)` from the generated package with the Kit runtime on the host's Python path. The returned server class takes the directory containing the database. The [listener](../../runtime/aiv_http.py) uses a bounded pool of workers and admits only IPv4 loopback. A plan with a Boolean as its integer limit, an extra field or an unknown action cannot reach the callback. Static validation checks the declaration. Runtime validation checks the initial JSON answer. Follow-up worker exchanges inside custom adapters remain their responsibility.

The field vocabulary is `String`, `Int`, `Bool`, `Natural`, `Positive`, `Status`, `Strings`, `Pairs`, `Digest` and `Relative`. A digest is 64 lowercase hexadecimal characters. Relative names have restricted segments. Names alone cannot guarantee filesystem confinement. Optional `aliases` maps external `/prefix/*.suffix` digest paths to a path inside the mount. `absent` lists name-only missing actions or actions carrying status 404. `stateless` actions bypass the database and receive no connection. Other actions use one read snapshot. The standalone profile exposes only fixed, JSON-compatible projections with a row limit between 1 and 1,000. The public reader does not apply filters. A filter declaration makes a predicate available to a custom host. Only expose a view when every row is safe to return. The top-level limit does not bound the number of related rows, body bytes or SQL work. There is no authentication in this listener.

The [document test](../../tools/cli/tests/infra_documents.rs) is a complete example of a versioned store. A required string primary key identifies a document across kinds. Map partition, draft, revision and nullable live text to distinct columns. Also map the integer ownership flag and two nullable timestamps. Each column has one role. Declare the allowed kinds and any reference lookups. A reference selects an ID and a string or constant from rows with the hidden flag cleared. Ambiguous IDs abort the operation.

The host first authenticates, then the [transaction protocol](service.md) checks the intent against current facts. The generated writer requires an open transaction. Start uses a new ID, save updates only the draft, publish changes both copies, and withdraw clears only the published copy. Updates compare the kind, key and revision. An unchanged document can reuse the prior bytes even when key order differs. The issuer, request fields, application-specific validation, transaction scope and receipt storage still matter. A type-correct vote can approve the wrong change.

## Two defects found during the port

A deliberate change once let a read view select the draft under the name of the published field. A disposable record returned its private value. The compiler now records the draft role declared by the document contract and rejects any direct use of that column in generated read projections, aliases, filters (including reverse foreign-key existence), ordering and fallbacks with I002. The editor still reads drafts via its own state operation. This protection depends on the approved role declaration. It does not cover arbitrary confidential fields, copied data or hand-written host queries.

A separate run failed during simultaneous first use. Four initializers had finished or were starting schema work while another tried to switch SQLite journal mode. The bundle now establishes WAL before taking the schema write lock and retries only a busy mode change within a bounded interval. A crash inside DDL still has to roll the entire schema back. The [regression test](../../tools/cli/tests/infra_documents.rs) starts eight initializers per fresh database and checks a single seed set and the receipt table. Existing databases undergo a column compatibility check. Migrations remain explicit. Refresh applies additional shape and dependency checks.

## Cost in the larger application

Both snapshots use the same six Aiv rule files. Count each file separately with `o200k_base`. The [public aggregate](../../bench/rooms/boundary.json) excludes product data and names. The original implementation, source hashes and detailed HTTP comparisons remain in the private trial. Its source checkout stayed read-only.

| Authored source | Before | Generated infrastructure | Difference |
|---|---:|---:|---:|
| Aiv rules and policies | 10,818 | 10,818 | 0 |
| Application Python, including inline SQL | 32,217 | 24,721 | −7,496 |
| Handwritten schema | 2,137 | 0 | −2,137 |
| Contracts | 0 | 5,175 | +5,175 |
| **Application total** | **45,172** | **40,714** | **−9.87%** |
| Setup | 632 | 632 | 0 |
| Shared service runtime | 5,089 | 14,087 | +8,998 |
| Generator | 0 | 15,271 | +15,271 |
| Kit integration files | 3,977 | 4,547 | +570 |
| **Maintained subtotal** | **54,870** | **75,251** | **+37.14%** |

The subtotal covers setup, the whole service runtime, packager, generator and both complete Kit integration files. It excludes unrelated compiler modules, tests, tools for the experiment and data. The eight generated files add 23,723 output tokens. Applications need not send these files to a model. The extra shared implementation is 24,839 tokens. At unchanged savings and zero additional tooling cost, six comparable ports would offset that source difference. This calculation says nothing about maintenance hours or future delivery success.

The schema had 168 nonblank, non-comment lines. An approximate count of Python lines containing uppercase SQL keywords fell from 119 to 76. Combining the two measures gives 287 to 76. A line count mixes formatting and statements. The shared runtime gained SQL and the generated schema has 337 nonblank, non-comment lines. No standalone SQL file or manual SQL inside the application catalogue and delivery readers is required. Account operations, indexing, media, editing and publication still use trusted, product-specific code. This service is a hybrid.

## Can an unfamiliar author deliver a service?

Three fresh GPT-6.3 Astra contexts at Ultra received the [same product brief](https://github.com/adnumaro/aivlang/blob/v0.3.0-dev.3/bench/rooms/brief.txt). Each submitted one untested draft. Two authors had only an Aiv example and an invocation. The third had Python 3.13 and its standard library. All three passed seven HTTP probes, initial schema and seed checks, an external database edit and one restart. The evaluator added 57 rooms and checked that a caller could not retrieve a secret field or bypass the 50-row limit.

| First draft | Brief | Example | Submitted files | Sum |
|---|---:|---:|---:|---:|
| Aiv with [notebook](../../examples/notebook/) | 278 | 397 | 316 | 991 |
| Aiv with [compact card](https://github.com/adnumaro/aivlang/blob/v0.3.0-dev.3/bench/rooms/tiny.txt) | 278 | 270 | 258 | 806 |
| [Python standard library](../../bench/rooms/pyroom/main.py) | 278 | 0 | 661 | 939 |

At the [tag of dev.11](../../bench/README.md#replay-an-old-trial) use `just read-card` for the short example and `uv run bench/rooms/replay.py --check` to [replay](../../bench/rooms/replay.py) the [stored drafts](../../bench/rooms/results.json). The short example saved 133 visible tokens relative to this Python draft. The longer example cost 52 more. These are brief, example and source counts only. No billing, tool logs, orchestration, implicit model context or hidden reasoning are counted. The trial uses one author per arm, public checks and a task close to the examples. The Aiv runtime supplies service features that a Python framework could also provide. This experiment cannot isolate syntax, unfamiliarity or model-wide error rates.

In the [loopback speed probe](https://github.com/adnumaro/aivlang/blob/v0.3.0-dev.3/bench/rooms/timing.json), the Aiv notebook and compact drafts took 1.378 and 1.438 ms at p50. Python took 0.325 ms. The [runner](../../bench/rooms/timing.py) used all six server orders with three warmups and 40 measured connections per arm and order. The service had only two rooms. The Python application used one process and an open SQLite connection. Each generated request used a worker pipe and a new read snapshot. Other development activity shared the machine. The measurement warrants profiling those costs before adding more convenience features.

## Performance on the public workloads

The [six-language control](../../bench/runs/dev7/results.json) reuses the same programs and the [workflow benchmark](../../bench/runs/dev7/speed.json) reuses the same event sequences. The 2,000-event columns report median milliseconds per batch. Inventory columns show millions of calls per second. These loops exclude HTTP and database I/O.

| Language | Inventory · 1 worker | Inventory · 8 workers | Long path · ms | Interleaved · ms |
|---|---:|---:|---:|---:|
| Aiv on BEAM | 19.07 | 131.19 | 17.804 | 14.099 |
| Gleam | 20.94 | 120.31 | 2.191 | 1.241 |
| Elixir | 18.99 | 122.34 | 1.330 | 0.733 |
| Go | 52.71 | 328.83 | 0.528 | 0.176 |
| Rust | 188.42 | 995.75 | 0.560 | 0.139 |
| C++ | 183.04 | 1,072.87 | 0.676 | 0.198 |

The unindexed Aiv application remains the slowest here. With the [shared dictionary](../../bench/runs/dev7/indexed.json), the median of three submissions for the same long path is 1.334 ms in Aiv and 1.346 ms in Gleam. The data structure matters more than the small difference between those two medians. On a separate [integer transfer workload](../../bench/runs/dev7/native.json), the specialized Aiv compiler gave 172.82 million calls per second with one worker and 917.05 with eight. The backend runs on BEAM. It does not use this native compiler.

The [reservation worker](../../bench/runs/dev7/paired.json) processed 10,478 decisions per second in Aiv, 10,094 in Gleam and 18,096 in Python through a local pipe. On the [durable trial](../../bench/runs/dev7/recovery.json), median throughput was 673 calls per second with one client and 2,474 with eight. Median commit p95 was 3.309 ms and 7.647 ms respectively. The three races each committed once. The seven remaining submissions were replays, stale writes or conflicts according to the scenario.

In the [change trial](../../bench/runs/dev7/scale.json), all six implementations accommodated the extension with zero edits to existing callers at 1, 32 and 256 callers. In the [worker comparison](../../bench/runs/dev7/paired.json), both checked variants rejected a side effect under a pure entry. All variants accepted an incorrect business decision. The median time to the first response after killing the writer was 152.062 ms before commit and 4.315 ms after commit, each over three samples. These small recovery samples do not predict production downtime.

Use the dev.7 selectors in [benchmarks](benchmarks.md), [native compilation](native.md) and [service recovery](service.md) to compare runs on this machine. These figures characterize implementations and local conditions. They do not measure error rates on future tasks or a speedup caused by infrastructure generation. The public timing run preceded the final contract guards and WAL startup fix. Neither code path runs in those twelve workloads. At the [tag of dev.11](../../bench/README.md#replay-an-old-trial), `just bench-check` replays the saved programs.

## What the backend replay established

The private reference ran a PHP application with PostgreSQL in isolated containers. The candidate rebuilt its own catalogue from approved inputs. No application code, production records, credentials or fixtures from that service are in the public repository. The public notebook and room services are separate reproductions of the technique.

- The new schema matched the 27 tables, 234 columns, 21 foreign keys, 48 indexes and six seeds of the previous schema. A detached snapshot of 14,999 rows survived a copy and integrity check. Six ordered mobile collections matched including compressed bytes.
- The independent comparison matched all 779 HTTP cases, including 77 cache validations and a range of errors. The candidate passed all 43 additional tests. Each original and candidate lifecycle completed 27 matching checkpoints with 21 committed edits, three stale rejections and 153 reads per application.
- Strict input handling agreed on 239 of 261 decisions. The original accepted 22 values with types outside the strict contract. A separate compatibility translator matched 261 of 261. This does not imply full product parity.
- Seven seeded structural errors failed validation across the six contract families. Substituting a real author field for a URL field still compiled. Both were strings. The checks cannot establish the meaning of the field.
- After the WAL change, 50 races of eight threads and 25 races of eight separate processes completed successfully. Each fresh database had one set of six seeds, no receipts and clean foreign key and integrity checks.
- The two deployments have different storage engines, HTTP servers and process isolation. Their local timing difference cannot establish a language speedup. The more relevant comparison uses a fixed worker and database across both revisions of the adapter.

## Cost of the generated adapters

The private comparison used the same worker bytes, four workers per service, two local servers and a single read-only database from a fresh import. Each of the 15 operations ran on both servers with three warmups and 30 measured new connections. The starting server alternated across operations. All 990 requests matched their expected status and body hash. The shared database hash remained unchanged.

| Metric across 15 operations | Handwritten host | Generated host | Median of paired changes |
|---|---:|---:|---:|
| Median operation p50 | 2.396 ms | 2.485 ms | +3.41% |
| Median operation p95 | 3.138 ms | 3.195 ms | −2.71% |

The final column takes the median of the 15 relative changes. The first two columns summarize each host separately. A median of ratios can have the opposite sign from the ratio of medians. The generated host was faster on four operation medians and nine p95 values. One large list took 4.860 ms before and 5.255 ms after at p50. One block per operation is insufficient to identify small changes reliably. The evidence supports a reduction in handwritten application code. It does not show a general latency improvement.

In the mixed trial, eight readers completed 256 requests during 24 publications. Read p50 was 12.158 ms and p95 was 17.785 ms. For 48 identical submissions the store recorded one mutation and 47 replays. Eleven of twelve conflicting writers received stale-revision failures. Recovery worked on both sides of commit, including a lost reply. A reimport preserved operator edits and the selected generation for an open reader.

A second full comparison after the final static checks produced the same eight generated files. All 990 HTTP checks passed again. Five of fifteen operations improved at p50 and six at p95. The median relative differences were +2.16% at p50 and +0.71% at p95. The exercise list moved from 4.926 to 5.273 ms. For the separate two-room trial a second timing run returned 1.497 ms, 1.489 ms and 0.313 ms at p50 for the notebook, compact and Python versions.

**The same generator worked with stock Gleam and Aiv policy checks.** Four projects per arm passed the same 779 reference responses, 43 tests and transactional checks. All eight generated files matched byte for byte. The six rule modules cost 10,652 tokens in each language. Application totals including policies and package manifests were 40,714 in Aiv and 40,798 in checked Gleam. The difference is in configuration. A mechanical port does not measure independent delivery cost. The next test should change behavior under a protected specification and measure both author effort and time to a correct deployment.
