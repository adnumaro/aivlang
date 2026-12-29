# List accessible records

> **Frozen at 0.3.0-dev.15.** This chapter describes that version and gets no more changes. For the current version read [Access and roles](../guide/pages/access-and-roles.md).

This chapter covers listing with operator-assigned keys. [Private collections](owned.md) add POST and scope listing to one authenticated owner when `owned` is set.

To render readable records as linked HTML pages, declare [`web.ui.row`](ssr.md#list-records-across-pages). It uses the same grants and key order in a separate service profile and leaves this JSON route closed.

To publish lists inside a record, use [related collections](related.md). Choose [independent documents](documents.md) for separate revisions. The [contract comparison](web.md#choose-a-transaction-boundary) explains how access, atomicity and collaboration interact.

Add `collection = true` under `[web]` in either manifest form. For example, a two-module service with an existing access contract can use this section.

```toml
[web]
service = "task"
base = "/tasks"
collection = true
queries = ["estimate"]
```

This enables `GET /tasks` with the same bearer token as `GET /tasks/{key}`. Omission or `false` keeps the collection route absent. Inspect the contract with `bin/aivk inspect PROJECT --web`. Enabling discovery changes the access policy. Activate a matching identity directory before serving the new route. The storage identity stays the same.

```http
GET /tasks?limit=2 HTTP/1.1
Host: 127.0.0.1:8080
Authorization: Bearer <token>
```

```json
{"items":[{"key":"alpha","version":3},{"key":"beta","version":1}],"next":"beta"}
```

For the next page, send `GET /tasks?limit=2&after=beta`. Stop when `next` is `null`. Only a further accessible record produces a cursor. Each item contains the key and its current committed version. Use the record route for the caller's permitted fields.

- `limit` defaults to 20 and accepts canonical decimal integers from 1 through 100.
- `after` is an exclusive lower bound in ascending ASCII byte order. It accepts a literal web key of 1–128 letters, digits or `._:-`, excluding `.` and `..`. The bound need not exist or be accessible.
- Use each parameter at most once in either order. Omit the query string for the first page with the default size. Unknown parameters, empty values, percent escapes and request bodies are invalid.
- Pages use live grants. A cursor confers no authority. A new grant or insertion at or before the cursor requires restarting the listing to see it. There is no snapshot across requests.

## Authority and storage

Only a caller who could read the web record as owner, editor or member may discover it. A known subject with no matching records gets `{"items":[],"next":null}`. No item or cursor conveys a grant, role, count, field value or approval. Choose identifiers suitable for disclosure to every reader of that record. Keys and cursors can appear in client URLs.

The [host](../../packages/http/web.hrl) resolves the token against the [active directory](access.md#activate-a-directory) under the same PostgreSQL contract lock as individual reads. It filters the directory, orders the eligible keys and sends their keyed indexes to PostgreSQL. One SQL cursor selects the latest revision of each existing record in a single snapshot. The host opens at most `limit + 1` sealed frames in batches of eight, checks the original keys and any SQL projections, then rechecks the directory before commit. The extra frame determines whether another page exists. The directory scan still scales with the size of the grant file, which is limited to 1 MiB.

The [independent document profile](indexes.md) can authenticate project and document revisions from short frame prefixes, including the lookahead. A [distributed project listing](shards.md) uses a separate cursor and a bound of `limit + 1` revisions per primary before merging the results.

A missing or invalid bearer, disabled grants, a stale directory or a failed frame check produces the same 403 denial. Invalid query parameters or a nonempty GET body produce 400. Unsupported methods on the enabled base produce 405 with `Allow: GET` for operator-assigned keys or `Allow: GET, POST` for private collections. An unpublished base returns 404. The authenticated pipe keeps its existing single-record commands.

## Verification

[Compiler checks](../../tools/cli/tests/web_service.rs) compare both manifest forms, the generated OpenAPI schema and the default policy. [Live checks](../../tools/cli/tests/access_postgres/collection.rs) create 101 synthetic tasks in reverse order, page at the default and maximum sizes, revoke access during a blocked read, and check a damaged frame. The [publication test](../../tools/cli/tests/access_postgres/web.rs) also checks an altered SQL projection.

```sh
cargo test --locked --offline --test web --test web_service --test access_offline
# For the live checks, set AIV_TEST_DATABASE_URL to a disposable loopback PostgreSQL database.
cargo test --locked --test access_postgres web:: -- --test-threads=1
```
