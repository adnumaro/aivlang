# Typed HTTP services

> **Frozen at 0.3.0-dev.15.** This chapter describes that version and gets no more changes. For the current version read [Your first web service](../guide/pages/first-web-service.md) and [Transactions and votes](../guide/pages/transactions-and-votes.md).

Use the [web starter](starter.md) to create a new application. Add [collection access](collection.md) only if readers may discover the keys of existing records. The server Kit embeds the [Aiv PostgreSQL client](../../packages/postgres/README.md) in each generated service. Build a [single executable](bundle.md) to run the application on another OTP host.

The optional [web UI](ssr.md) renders HTML on this same listener. A supplied `Origin` must match the configured scheme and authority. The host rejects cross-site and same-site cross-origin Fetch Metadata. Browser forms additionally require an explicit origin and a CSRF token. A session cookie never authorizes a JSON operation.

## Choose a transaction boundary

| Requirement | Contract | Source of truth |
|---|---|---|
| Discover permitted keys and revisions | [Collection](collection.md) | Live record grants |
| Allocate private records under a quota | [Private creation](owned.md) | Owner directory and host keys |
| Reserve positions and apply typed commands to child records | [Records](records.md) | Parent lock, child revisions and actor-bound receipts |
| Change several lists atomically | [Related lists](related.md) | One project revision and vote |
| Edit sibling documents independently | [Documents](documents.md) | One vote per local revision and checked cross-document links |
| Share presence and signal a new revision | [Collaboration](collaboration.md) | Checked reread of the project or document |

Use `aivk inspect PROJECT --web` to export exactly the selected routes. Begin with a fresh namespace when changing storage layout. The [architecture](diagrams.md#choosing-one-revision) explains which relationships the host enforces.

## Run the task tracker

Run `just tasks` with the [local toolchain](../../README.md#build-and-run), Docker, jq, curl and openssl. Copy the printed commands into a second terminal. The [launcher](../../packages/postgres/tasks.sh) creates an empty PostgreSQL 19 cluster on loopback. It provisions the service login, encryption key and separate owner and member credentials in a disposable environment. Keep the two curl configuration files private. Ctrl-C removes the process, containers and temporary files. A machine crash or forced termination of the wrapper can interrupt cleanup. Use `just tasks-check` for the automated run.

| Request | What to expect |
|---|---|
| Owner `PUT /tasks/demo` | The first accepted write returns a receipt for version 1. Repeat the same command to recover the receipt. |
| Owner `GET /tasks/demo` | The response includes the private notes. |
| Member `GET /tasks/demo` | Only title, status and effort are visible. |
| Member `POST /tasks/demo/estimate` with `{"hours_per_day":4}` | Nine hours of work take three days. The result names the record revision. |
| Same POST with a string in place of the integer | The record decoder returns 400. |
| Same POST with zero capacity | The Aiv function returns a typed error. HTTP returns 422 and identifies the field. |

## Start with two modules

Run `bin/aivk teach --service --encryption` for an example. Append the encryption and PostgreSQL sections to `aiv.toml`, replacing the example key reference and role with operator-approved settings. Keep the actual key out of the project. The [lesson check](../../tools/cli/tests/teaching.rs) compiles the printed sections and inspects the generated contract.

For the [explicit task service](../../examples/tasks/aiv.toml), keep the `[access]`, `[encryption]` and `[postgres]` sections and replace the rest of the manifest with these lines. Remove the `Summary(effort Int, status Status)` line from the domain. The [starter](starter.md) already makes both changes.

```toml
[web]
service = "task"
base = "/tasks"
queries.estimate = ["effort", "status"]
```

The compiler expects `src/domain.aivl` and `src/task.aivl`. The entry is `task.main`. Only `main` and `estimate` are exported by `task`. Its imports are `domain` and `aiv/tx`. No effect grants are added. The query maps to `task.estimate` and can see only fields authorized for members. Omit `queries` to expose no custom calculation. Read and owner write routes still exist. A publication route still requires explicit approval in `[access]`.

H003 rejects combining the short form with `entry`, `modules` or `web.post`. The [manifest parser](../../compiler/transition/src/manifest.rs) expands the short form before the ordinary checks. A file in `src/` cannot add a module, route or permission by existing. Use explicit modules when the service needs other helpers or a distinct public route name. Keep the policy under independent review in either form.

The short and explicit forms produce [identical API and access reports](evidence.md#generating-a-service-module-graph). Read the explicit version when moving beyond the fixed pair of modules.

## Generate the query record

`queries.estimate` fixes the ordered fields for one route. The proposal in `main` names the stored type `Task`. The first parameter of `estimate` names a fresh type `Summary`. Keep the [function](../../examples/tasks/src/task.aivl) unchanged.

```aiv
estimate task Summary request Estimate =
  let hours = request.hours_per_day
  hours <= 0 -> Error(InvalidCapacity("hours_per_day"))
  task.status == Done -> Ok(Plan(days: 0, completed: True))
  _ -> Ok(Plan(days: (task.effort + hours - 1) / hours, completed: False))
```

The [compiler](../../tools/cli/src/web/projection.rs) copies the selected field annotations into a new domain record before inference. Its constructor follows selection order, even when the stored record lists `status` first. The ordinary web checker then verifies the exact field set, nominal types and member access. See the [two independent queries](../../examples/shipments/aiv.toml) for nested records, lists and nullable values.

```sh
bin/aivk teach shipment.track examples/shipments
bin/aivk discover shipment.track examples/shipments --name History
bin/aivk inspect examples/shipments --json
bin/aivk inspect examples/shipments --web
```

- Each route gets a distinct nominal type, even for equal field lists. A normal annotation or an existing `[inputs]` contract supplies its name. H005 rejects a missing type, a name collision, an empty selection or repeated fields. Keep generated names out of the domain source. The existing limit of 256 wire nodes includes the record itself.
- Select top-level fields only. Each selection includes the entire nested value. Adding a new member field leaves every selection unchanged. H002 rejects missing fields and fields restricted to an editor or owner. Accessing an unselected field in the body fails type checking.
- Use the table with `web.service` for all generated views in the service. Existing `queries = ["estimate"]` projects supply their own records. Keep that contract for shared or hand-written views. Explicit module graphs use `web.post`. Neither form can override a generated record. If a request or reply reuses the generated type, a selection change also affects the HTTP contract.
- Protect the manifest, domain, signature and identity directory independently of body edits. A compatible change of nominal type can pass compilation. Check `access.policy` and the field lists in `inspect --json` against the approved snapshot. Changing the selection, its order, a nested type or visibility requires [directory approval](access.md#activate-a-directory). OpenAPI alone can miss a change to an internal view. A retained ticket also allows `aivk evidence PROJECT --require-base BASE` to reject changed inputs with V003. The disposable development directory is regenerated on each run.

[Two controlled comparisons](evidence.md#generating-query-records) cover migration, rejected edits and the limits of these checks.

## From a function to a route

The [manifest](../../examples/tasks/aiv.toml) selects one base and explicitly names every application query. Exporting another function will never publish it.

```toml
[web]
base = "/tasks"

[web.post]
estimate = "task.estimate"
```

Here the [domain](../../examples/tasks/src/domain.aivl) declares `Summary` explicitly. The same [operation](../../examples/tasks/src/task.aivl) runs with either contract. The host handles HTTP, authorization, loading and field filtering.

The Kit derives a closed decoder and encoder from the inferred types. A handler takes two public records and returns a public record or a `Result` with separate success and rejection records. A missing field is invalid even for a nullable field. Provide explicit JSON null for absence. Reject extra or duplicate keys, unknown enum values and ambiguous BEAM tags. Aiv lists, nested records, Booleans, integers, strings, fieldless enums and nullable values use the [same shape checker](../../tools/cli/src/typed_vote.rs) as the transaction. Rejections are public data for the caller. Never return credentials in an application error.

```sh
bin/aivk teach --web
bin/aivk check examples/tasks
bin/aivk inspect examples/tasks --json
bin/aivk inspect examples/tasks --web
bin/aivk evidence examples/tasks
```

`aivk evidence` needs a [declaration of private terms](terms.md#declare-the-terms) on the command.

`--json` includes static routes and their permitted field sets. `--web` emits a local [OpenAPI 3.1.1](https://spec.openapis.org/oas/v3.1.1.html) document. It describes the accepted bodies, each role's read projection and the typed success and rejection responses. It is an operator artifact and includes field names across roles. The listener serves no documentation route. The evidence command records a digest of the compact JSON document without the trailing newline and a query count. Neither proves which binary is running.

## Authority and recovery

[H001](../../tools/cli/src/web.rs) rejects a missing access contract, a reserved route such as `publish`, an invalid name or a handler outside the exported surface. Choose one lowercase base segment of up to 64 characters, starting with a letter, followed by letters, digits or underscores. The same restriction applies to each of up to 32 query names. [H002](../../tools/cli/tests/web.rs) rejects private fields, unknown fields and mismatched nominal types in the view. Even the owner gets the same restricted view inside a query. The [access checker](../../tools/cli/src/access.rs) requires the entire application to be pure. The [host](../../packages/http/web.hrl) resolves only generated routes and never turns user text into an Erlang atom.

```diagram
HTTP request | Match method and exact path, reject ambiguous framing and duplicate keys
Authenticated snapshot | Check actor and active directory, open the sealed row and filter fields
Query | Project only the declared member fields, decode the request and call pure Aiv
Result | Return the snapshot revision and a typed response or refusal
Trace | Record the final HTTP status separately from the authorized storage read
```

A write takes a request ID, expected version and exact proposed value. The path supplies the sole key. Owner writes pass through the existing guarded PostgreSQL transaction, including receipt checks and grant revalidation. The task vote permits creation in `Open` and only the change to `Done`, preserving title, effort and notes. A project with a reviewed publication rule also gets `POST /base/{key}/publish` using only ID and version. The host applies the [existing quorum](access.md#who-can-publish). A web resource has no HTTP `POST /` handler. The separate authenticated pipe remains available.

Use the [directory protocol](access.md#activate-a-directory) for a persistent test database. Changing routes, their handler bindings, wire shapes or access policy requires a matching directory and activation. Changing only a handler body still requires application review. The storage identity stays stable for a route-only change. The authenticated read finishes before query execution. A later update or revocation cannot recall that snapshot. Its version is included so the client can detect stale results.

## Measured boundaries

`just tasks-check` issues eight concurrent identical PUTs for the initial task. Every response must confirm the same first version. An independent SQL count must find one row in the encrypted ledger. A member read omits private notes and the estimate is three days. This is a retry check under contention on a disposable host. It provides no sustained throughput estimate.

The two Aiv sources and explicit manifest occupy 1,142 bytes and 318 tokens using either o200k_base or cl100k_base, including newlines. [The derived manifest](evidence.md#generating-a-service-module-graph) reduces the total to 282. [Generating the query record](evidence.md#generating-query-records) reduces it to 279. [Grouping the approved reads](evidence.md#grouping-read-approvals) brings it to 272. OpenAPI costs 1,266 and 1,209 tokens on the two encoders. Keep the generated document with the controller unless the author needs to inspect it. These counts exclude product prose, deliberation, tools and repairs.

Swagger Parser 12.1.0 accepted the document. Hyperjump 1.18.1 accepted its structure against the [OpenAPI 3.1 schema](https://spec.openapis.org/oas/3.1/schema/2025-09-15). Six representative request and response instances passed their schemas and six mutations failed. An earlier direct Ajv 8.17.1 run with that meta-schema required a parameter object inside its own `schema` attribute. The two independent tools accepted the original document unchanged. This check covers a sample of the transport, with authorization and domain rules still enforced at execution.

## Build a different service

The [parcel delivery trial](../../bench/web/README.md) used the same compiler and host. [Replay it from its tag](../../bench/README.md#replay-an-old-trial). To change the domain, review these names together.

1. The manifest `entry` names the module containing `main`. List the domain module too. Export `main` and the named query. Grant the vote module imports for `domain` and `aiv/tx` if it uses `Commit`.
2. Write `main key next Parcel prior =`. The saved trial has a fully annotated header in the syntax of its release. Use an indented `case prior` with branches for `Error(Nil)` and `Ok(old)`. Bind a Boolean or extract a helper if a branch has several decision rows.
3. Keep the allowed fields, route bindings and deployment identity under separate review. Check with `aivk inspect PROJECT --json`. Only then activate an identity directory. The [private operator setup](access.md#activate-a-directory) and the [disposable launcher](../../packages/postgres/web-demo.sh) serve different purposes.

## An inventory service

The [inventory trial](https://github.com/adnumaro/aivlang/blob/v0.3.0-dev.3/bench/web/stock.md) exercises owner-only creation and updates, a private cost field, and a typed quote for an order that may exceed current stock. It keeps the repaired application and [an independent submission that worked on the first attempt](https://github.com/adnumaro/aivlang/blob/v0.3.0-dev.3/bench/web/stock-d/src/stock.aivl). Four of the five original submissions failed to compile. H002 caught the use of an entire stored record as a quote input. H004 flags an unsupported `access.write` declaration without printing its value. Stop and review the requirement if owner-only writes are insufficient.

The [HTTP worker](../../packages/http/web.hrl) receives only the fields in the checked projection. The [generated selector](../../tools/cli/src/web.rs) filters before starting the process. The worker also validates the closed shape.

The [additional contention test](https://github.com/adnumaro/aivlang/blob/v0.3.0-dev.3/bench/web/stock.md#additional-contention-check) uses eight distinct requests for the same version. Both inventory implementations recorded one additional revision. A different actor or proposed value could not recover the winning receipt. An identical retry by the same actor could.

## What this preview covers

[Live tests](../../tools/cli/tests/access_postgres/web.rs) exercise authenticated reads, receipt replay after restart, revoked grants, owner-only transitions, editorial publication and method rejection. A [second query](../../tools/cli/tests/access_postgres/query.rs) checks nested nullable lists, the worker deadline and recovery. Queries get a monitored BEAM worker with a one-second wait and four million heap words. The HTTP listener caps incoming bodies and generated query replies at 1 MiB. Execution limits do not bound total VM memory.

Each listener serves one guarded resource family with operator-issued tokens. The default mode requires preapproved keys. [Private collections](owned.md) allocate bounded record slots per owner. Plain HTTP is restricted to loopback. A deployment can opt in to [HTTPS on a controlled network](transport.md). The optional collection route lists existing authorized records. The base record has no DELETE route. [Related lists](related.md) support removal, [independent documents](documents.md) retire deleted root IDs and [rooms](collaboration.md) stream revisions. Signup and automatic certificate renewal remain outside this preview.

Use the exact published `Host`, including a non-default port. JSON operations require a positive decimal `Content-Length` up to 1 MiB and `Content-Type: application/json` without parameters. The media type comparison ignores case. A wrong authority, unsupported media type or empty body on such a request returns 400. Send GET requests without a body. The [roadmap](roadmap.md) tracks the next steps toward a general application service.
