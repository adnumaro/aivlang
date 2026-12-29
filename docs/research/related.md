# Related collections in one transaction

> **Frozen at 0.3.0-dev.15.** This chapter describes that version and gets no more changes. For the current version read [Related lists and documents](../guide/pages/lists-and-documents.md).

A project can own flows, nodes, connections, character sheets, scenes, layers, pins and private notes. Each project has one key, access grant and revision. Each collection has its own local item IDs. One change can create a connection, both endpoint nodes and their flow. Readers see the complete result at the next revision or the previous revision if any part fails.

Use this for small graphs that fit in a single encrypted record and benefit from one conflict boundary. The [example contract](../../examples/narrative/aiv.toml) publishes eight collections under one base. The [record definitions](../../examples/narrative/src/domain.aivl) supply the item types. The [Aiv application](../../examples/narrative/src/project.aivl) checks business rules and renders dialogue.

The same example enables [collaborative rooms](collaboration.md) for flows and scenes. Omit `web.collaborate` to use only strict whole-item changes.

For projects that need separate storage and revisions for each flow, scene or sheet, see [independent documents](documents.md). This requires a new namespace and a vote that can validate each document in isolation.

## Try it locally

With the server Kit, OTP and local Docker installed, run these commands from the repository root.

```sh
aivk inspect examples/narrative --web
aivk dev examples/narrative
```

Keep the development process running. In another terminal, set `url`, `owner`, `editor` and `member` to the corresponding values in its readiness JSON. The URL already includes `/projects/demo`. The three files are private curl configurations. Stop the process after the trial to remove its disposable database and credentials.

```sh
curl -q --config "$owner" -X PUT "$url" --data '{
  "id":"init","version":0,
  "value":{"title":"Harbour","sheets":[],"flows":[],"nodes":[],"connections":[],
           "scenes":[],"layers":[],"pins":[],"notes":[{"id":"draft","text":"For the owner"}]}
}'
curl -q --config "$owner" "$url/changes" --data '{
  "id":"intro","version":1,"changes":[
    {"collection":"connections","put":{"id":"e","flow":"main","source":"a","source_port":"go","target":"b","target_port":"in"}},
    {"collection":"nodes","put":{"id":"a","flow":"main","speaker":"captain","text":"Welcome!"}},
    {"collection":"nodes","put":{"id":"b","flow":"main","speaker":null,"text":"The ship departs."}},
    {"collection":"pins","put":{"id":"dock","scene":"port","layer":"ground","sheet":"captain","flow":"main"}},
    {"collection":"layers","put":{"id":"ground","scene":"port"}},
    {"collection":"scenes","put":{"id":"port","name":"Port"}},
    {"collection":"sheets","put":{"id":"captain","name":"Captain"}},
    {"collection":"flows","put":{"id":"main","name":"Crossing"}}
  ]
}'
curl -q --config "$member" "$url/nodes?flow=main&limit=1"
curl -q --config "$member" "$url/sheets/captain/references"
curl -q --config "$member" "$url/dialogue" --data '{"flow":"main"}'
curl -q --config "$member" "$url/notes"
```

The two commits return versions 1 and 2. The first page ends at node `a`. The reverse lookup identifies both uses of the captain.

```json
{"key":"demo","version":2,"items":[
  {"collection":"nodes","field":"speaker","id":"a"},
  {"collection":"pins","field":"sheet","id":"dock"}
],"next":null}
```

The dialogue query resolves the character name from the sheet, keeping a narrator's speaker null. It receives only nodes and sheets. The final request for private notes returns 403.

## Group list readers

To try the [role lists](access.md#group-approved-reads-by-role), replace the complete `[access]` table in a working copy of the narrative example. Keep the individual `write` settings, references and rooms fixed.

```toml
[access]
member = ["title", "sheets", "flows", "nodes", "connections", "scenes", "layers", "pins"]
owner = ["notes"]
```

The [collection control](../../tools/cli/tests/collection_roles.rs) also replaces `queries = ["dialogue"]` with `queries.dialogue = ["nodes", "sheets"]` and removes the manual `Script` type. The generated view preserves the same two lists. Changing either list to editor-only must block this query.

## Declare a relationship

Use `collection = true` and one table per published list, with either `web.service` or explicit modules. Here is the connection declaration from the example. Both destination collections also need declarations.

```toml
[web.collections.connections]
limit = 64
write = "editor"
refs = { flow = "flows", source = "nodes", target = "nodes" }
```

- Select 1–16 distinct top-level fields of type `List(T)` where `T` is a public record with a field `id String`. Each list requires a limit of 1–256 items. Omitting `web.collections` leaves the lists without routes of their own.
- Reference fields are `String` or `Result(String, Nil)`. Every field must be present in JSON. Only the latter accepts null. Both ends of a reference belong to the same parent. A list can reference itself. Multiple fields can point to the same list. Membership is checked on the final state, including unchanged items.
- Use lowercase names beginning with a letter, followed by lowercase letters, digits or underscores, up to 64 characters. Reserve `changes`, `publish` and named queries for other routes. Reserve `after`, `limit` and `id` in reference field names.
- A literal ID has 1–128 ASCII letters, digits or `._:-`, excluding the complete IDs `.` and `..`. Choose public identifiers suitable for URLs. IDs are unique within a list and may repeat in different lists or projects. In [private mode](owned.md) the host allocates the parent key. Clients still choose local IDs.
- The host validates uniqueness, bounds and destination existence. Aiv handles application invariants. Here a connection needs distinct nodes in its own flow and a unique pair of directed ports. A pin's layer must belong to its own scene. Reassigning a node or a layer rechecks existing connections or pins. General cycles, duplicate business keys and permissible state transitions are application decisions.

## Generated HTTP surface

| Request under `/projects/{key}` | Meaning |
| --- | --- |
| `GET /nodes?flow=main&limit=10&after=a` | Read nodes of one flow, ordered by item ID |
| `GET /connections?target=b` | Read edges ending at node b |
| `GET /nodes/a` | Read one complete visible item |
| `GET /sheets/captain/references` | Find each visible source collection, field and item referring to this sheet |
| `POST /changes` | Apply an ordered batch to an existing project |
| `POST /dialogue` | Run this example's pure named query on a typed projection |

Discovery at `GET /projects` still returns only readable project keys and revisions. The owner creates an authorized project with `PUT /projects/{key}` at version 0 or uses `POST /projects` with private allocation. An existing root can also be replaced in full by its owner. Adding item routes does not change the root read projection. A list omitted from `web.collections` can still be part of a root read if its read policy permits it.

Lists accept at most one exact reference filter. Both page forms use the [collection rules](collection.md) for literal parameters, an exclusive cursor, default limit 20 and maximum 100. The references route uses only `limit` and `after`, sorted by the full byte string `collection.field.id`. The ID can contain dots. Hidden sources contribute neither entries nor cursors. Each GET checks live permissions and returns the parent revision. Restart pagination if versions differ and the client needs a consistent view.

A batch contains a request `id`, a positive base `version` and 1–64 changes. Each change names a collection and provides a complete `put` item, a `remove` ID or a [collaborative edit](collaboration.md#edit-concurrently). Any put or removal requires the current version. Use a collection and ID pair once. Replacements retain their position, inserts append, and removing an absent item fails. Removal of a referenced item requires fixing all its links in the same commit. For example, after the trial an owner can remove the destination and its incoming edge together.

```json
{"id":"trim","version":2,"changes":[
  {"collection":"nodes","remove":"b"},
  {"collection":"connections","remove":"e"}
]}
```

A successful batch returns one receipt with the new project version. A malformed envelope or query returns 400. A denied grant, broken relation, rejected vote, invalid change, conflicting ID or stale put or removal yields 403. An authorized [edit-only conflict](collaboration.md#edit-concurrently) returns 409. An authorized lookup of an absent item returns 404. Unsupported methods on known routes return 405. After a conflict read the project again before preparing a new change. The authenticated pipe keeps its existing read and full replacement grammar. Full writes go through the same graph checks.

## Permission and storage boundaries

The default writer is the owner. An explicit `write = "editor"` grants the project's editors replacement and deletion of complete items in that list. Member reads use the existing field policy. Editors must be able to read each list they can change. Every reader of a link must also be able to read the destination. A hidden inbound link cannot target a list that an editor can delete. This avoids revealing a hidden reference through a delete failure. Private allocation permits owner writes only. Publication approvals and plaintext SQL projections are unavailable with related collections.

The [host](../../packages/server/related.hrl) resolves current authority for every operation and retry. It locks the request and root in the existing PostgreSQL transaction, checks the resulting graph and runs the Aiv vote before sealing a new revision. Shared request IDs are scoped to one subject and project across PUT and changes. Private request IDs are scoped to one owner across creation, PUT and changes. A retry matches the subject, key, revision and ordered operation content. It can recover a receipt after subsequent edits without reapplying a removal. The sealed batch commitment distinguishes a partial edit from a full replacement with the same result.

Start with a fresh namespace. The storage contract includes the typed shape, related mode, allocation mode and quota, collection names, capacities and reference mappings. Changing these requires a new namespace or a separately verified migration. Read and write permissions belong to the access policy. Activate a matching [operator directory](access.md#activate-a-directory) after changing them. Check the size of both projections before changing visibility or enabling editor writes.

## Operating limits

Every edit serializes and stores the full encrypted root. The stored frame and incoming HTTP body are each limited to 1 MiB. Services allowing editor writes reserve separate limits of 511 KiB each for the compact JSON objects of editor-visible and owner-only fields, with the remaining space reserved for metadata. This prevents an editor from measuring private content by filling the frame. Review any application rule that can reject an editor change based on hidden data. All project readers can observe that the revision changed.

The host opens one project and scans bounded in-memory lists. Pagination bounds replies. It does not reduce the work to decrypt a project. No independent item revisions, cross-project joins, automatic cascades, tombstones, persistent reverse indexes or multi-project transactions are provided. Two strict writes starting from the same revision compete even when changing unrelated lists. Collaborative edits can merge changes to independent fields. Large collaborative graphs need finer transaction boundaries and indexed relationships before deployment.

## Verification

[Offline checks](../../tools/cli/tests/related.rs) cover manifest validation, policy and storage separation, and generated OpenAPI. [HTTP tests](../../tools/cli/tests/access_postgres/related.rs) exercise synthetic projects with PostgreSQL, including simultaneous writers, revocation during requests, hidden uses, retries, restarts and key rotation.

```sh
cargo test --locked --offline --test related --test web --test web_service --test access_offline
# Supply AIV_TEST_DATABASE_URL for a disposable loopback PostgreSQL database.
cargo test --locked --test access_postgres web::related:: -- --test-threads=1
```
