# Independent documents in a shared project

> **Frozen at 0.3.0-dev.15.** This chapter describes that version and gets no more changes. For the current version read [Related lists and documents](../guide/pages/lists-and-documents.md).

A flow can own its nodes and connections while a scene owns its layers and pins. Both can reference the same character sheet. A text change in the flow writes one encrypted frame, leaves the scene and sheet revisions alone and refreshes the flow's own [collaboration room](collaboration.md).

Use [related collections](related.md) for a single transaction over the entire project. Choose documents when the application can validate each document independently and express cross-document integrity through references. The example uses [one manifest](../../examples/documents/aiv.toml), [one record model](../../examples/documents/src/domain.aivl) and [one Aiv vote](../../examples/documents/src/project.aivl).

## Declare the boundaries

Under `[web]` list the collections whose items own a revision.

```toml
documents = ["flows", "scenes", "sheets", "notes"]
```

The compiler places each remaining list using its declared references. A node has a required `flow String` and an optional `speaker Result(String, Nil)`. Only the flow can own every node. The same rule assigns connections to flows and layers to scenes. A pin has three required links to roots. Name its owner once.

```toml
[web.collections.pins]
within = "scene"
limit = 64
write = "editor"
refs = { scene = "scenes", layer = "layers", sheet = "sheets", flow = "flows" }
```

An explicit `within` names the field on the child. An ambiguous choice produces a diagnostic identifying the list. The compiler never chooses an owner from spelling or privileges. Use `aivk teach --documents`, `aivk inspect examples/documents --json` and `aivk inspect examples/documents --web` to see the short guide, resolved layout and generated HTTP contract.

- Declare every top-level list. Each document consists of one root and its local lists. All have identical read and write roles. Keep differently protected data, such as private notes, in a separate document.
- Required links must allow a first creation. If every flow needs a sheet and every sheet needs a flow, H001 reports the cycle, including mandatory children along the way. Make a link nullable only if the product allows an intermediate state. Otherwise keep a shared revision. A cycle entirely inside one document can be created as a batch. This check covers declared references. A business vote can still reject every initial state.
- A child ID belongs to one list inside one document. Two flows can both have node `a`. Local references must resolve in the resulting document. A link to another document names its root in the same project. Links to children in another document are rejected at compile time.
- Root limits count active documents of that kind in each project. Child limits apply to one document. Both range from 1 to 256. Select 1–16 list collections in total. Add `collaborate` to enable partial edits and select shared root lists for presence and event streaming.
- The profile requires per-project grants, `collection = true` and a new storage namespace. A changed partition or reference layout cannot reinterpret an existing ledger. For an existing aggregate, review the [migration procedure](repartition.md). Role and room changes require a matching grant activation and retain the same storage layout.
- This profile excludes private parent allocation, publication approvals, plaintext SQL fields and project-wide named queries. Omitting `documents` keeps one revision for the whole project.

The [grouped reads](related.md#group-list-readers) in the narrative example also cover the document example. Keep every child in the same read role as its root. To restrict scenes to editors, move `scenes`, `layers` and `pins` together from `member` to `editor` and review the new policy. The separate `write` settings must still agree. H001 rejects a named query across document revisions, including a generated view.

## Try it locally

Run `aivk dev examples/documents` from the repository root with the server Kit and local Docker ready. In another terminal set `url`, `owner`, `editor` and `member` from the readiness JSON. The URL ends with `/projects/demo`. The credentials are private curl configuration files. Stop the development process after the trial.

Create the immutable project metadata as the owner. Omit every collection. Then use the editor credential to create three documents at version zero. Each request can use the same ID because each document has an independent receipt scope.

```sh
curl -q --config "$owner" -X PUT "$url" --data '{
  "id":"init","version":0,"value":{"title":"Harbour"}
}'
curl -q --config "$editor" "$url/sheets/captain/changes" --data '{
  "id":"create","version":0,"changes":[
    {"collection":"sheets","put":{"id":"captain","name":"Captain"}}
  ]
}'
curl -q --config "$editor" "$url/flows/main/changes" --data '{
  "id":"create","version":0,"changes":[
    {"collection":"flows","put":{"id":"main","name":"Crossing"}},
    {"collection":"nodes","put":{"id":"a","flow":"main","speaker":"captain","text":"Welcome!"}}
  ]
}'
curl -q --config "$editor" "$url/scenes/port/changes" --data '{
  "id":"create","version":0,"changes":[
    {"collection":"scenes","put":{"id":"port","name":"Port"}},
    {"collection":"layers","put":{"id":"ground","scene":"port"}},
    {"collection":"pins","put":{"id":"dock","scene":"port","layer":"ground","sheet":"captain","flow":"main"}}
  ]
}'
```

Each document is now at version 1. Change one line, inspect the other documents and try to delete the referenced sheet.

```sh
curl -q --config "$editor" "$url/flows/main/changes" --data '{
  "id":"line","version":1,"changes":[
    {"collection":"nodes","edit":"a","set":{"text":"All aboard!"}}
  ]
}'
curl -q --config "$member" "$url/flows"
curl -q --config "$member" "$url/scenes/port"
curl -q --config "$member" "$url/sheets/captain/references"
curl -q --config "$editor" "$url/sheets/captain/changes" --data '{
  "id":"delete","version":1,"changes":[{"collection":"sheets","remove":"captain"}]
}'
```

The flow is now at version 2. The scene and sheet stay at version 1. The reverse lookup identifies the node and pin. The delete returns 403. Remove both references in their source documents before deleting the sheet.

## Generated operations

| Request under `/projects/{key}` | Result |
| --- | --- |
| `GET` | Read authorized project metadata at version 1. The list at `GET /projects` also reports only the metadata version. |
| `GET /flows?limit=10&after=main` | Read active IDs and individual versions in ascending ID byte order. The page has no common project revision. |
| `GET /flows/main` | Read one consistent snapshot containing `flows`, `nodes` and `connections`. |
| `POST /flows/main/changes` | Atomically apply 1–64 operations inside this document and maintain its external references. |
| `GET /sheets/captain/references` | Read visible inbound links from other documents. Follow `next` as an opaque `after` value. |
| `GET /flows/main/events` | Receive presence snapshots and the flow revision. A sibling edit never advances it. |
| `GET` or `POST /flows/main/presence` | Use the same heartbeat, tab and cursor protocol as a shared room. |

For changes use the version of the document named by the URL. Create at version 0 with one matching root and any local children. A later batch may put a whole item, remove one, or edit selected fields when collaboration is enabled. Use each list and item pair once per batch. Only pure edit batches may rebase across up to 16 local revisions. A version conflict returns 409. Invalid references, denied votes and missing write authority return 403. A document can be deleted only when the batch removes the root and all children and no incoming external links remain. Its ID stays retired. A deletion frees an active slot.

The request ID belongs to one actor, project, document type and document ID. A retry must reproduce the original base and ordered changes. It returns the original receipt under current authorization even after newer commits, restart or a storage key rotation. Reusing the ID for another intent fails. The project metadata has its own receipt scope.

## What the vote sees

In the [example vote](../../examples/documents/src/project.aivl) every node and edge already belongs to the path's flow. Each endpoint must resolve locally. The same applies to a pin and its layer. This removes two application joins that [one shared revision](../../examples/narrative/src/project.aivl) still needs. The author keeps decisions about text, self-loops, empty ports and duplicate connections. See the [measurements and controls](evidence.md#what-a-document-boundary-removes).

The Aiv input retains its original nominal type. The host supplies immutable metadata and the lists of the current document. All other list fields are empty. Creating the project validates metadata with all lists empty. A deleted document votes on an empty set of local lists. For a three-argument vote the key is the public project key and the prior value is the previous local snapshot, absent at creation. The Aiv vote still owns application rules such as allowed graph edges.

A predicate counting every flow in a project cannot be evaluated against this view. The host enforces declared quotas, references and access. Use an aggregate for business rules requiring a single snapshot or atomic update across multiple roots. Independent document reads can observe different commits. Clients that render the name of a referenced sheet should also track its own version.

## Storage and concurrency

The [runtime](../../packages/server/documents.hrl) stores immutable metadata, documents, active ID catalogs and inbound links as separate sealed entities in the existing PostgreSQL ledger. Catalogs change only at creation and deletion. An edit that leaves links intact writes only that document. The deep audit and key rotation operate on every encrypted history frame, including index history. Counting frames does not count business operations.

A writer first takes the existing request and document locks. It derives the changed targets from the old and proposed values, then acquires the required catalog and target locks in sorted order. A target deletion takes the same lock as its incoming link writers. The checks read the latest committed target and reverse index **after** acquiring those locks. One transaction covers every frame, the receipt, the final grant check and notification. A failed operation rolls back all of them.

Each target has a separate inbound index per source root collection. Read authorization selects the source buckets before computing their version sum, ordering links or returning a cursor. An invisible pin cannot change a member's page or visible reference revision. A reverse lookup tracks link membership, independent of the source and target content versions. Restart paging if the visible revision changes.

### Operating limits

Document listing holds a shared catalog lock while authenticating up to `limit + 1` revisions. [Authenticated document pages](indexes.md) normally use a 68-byte prefix per revision. Older frames and commands within 40 bytes of the maximum can require complete reads. Drain old hosts before the first upgraded write. Restart pagination after changes to visibility even if a visible reference revision appears unchanged. Deep audit authenticates stored histories. It does not reconstruct indexes from source documents. Capacity changes also affect the storage identity.

- Each request and each sealed command has a 1 MiB limit. Different documents in the same project can exceed 1 MiB in total. The metadata uses the existing separate 511 KiB visibility budgets in services allowing editor writes.
- A batch can change links to at most 64 distinct external targets. A single target accepts up to 1,024 inbound uses per source root collection. Smaller commits keep lock duration and index work bounded. Deleting a frequently referenced target requires detaching its uses first.
- Independent application hosts can serve the same namespace. By default they share one PostgreSQL primary. [Distribute projects](shards.md) to assign each project to one of several primaries. Concurrent edits to a single document still serialize. Membership changes serialize within a catalog and link changes can contend on a popular target. Transactions stay within one project.
- The [room limits](collaboration.md#execution-and-limits) still apply. The local document replaces the project as the revision and invalidation boundary.

## Verification

The [compiler tests](../../tools/cli/tests/documents.rs) compare explicit and inferred ownership, grants and layout changes. The [OpenAPI tests](../../tools/cli/tests/document_api.rs) verify the generated request and response schemas. The [live tests](../../tools/cli/tests/access_postgres/documents.rs) inspect the encrypted ledger, exercise quota rollback, access filtering, rotation and a project containing four 300 KiB documents. The [concurrency tests](../../tools/cli/tests/access_postgres/document_races.rs) hold one document lock while writing its sibling, force both orders of the link and deletion race, and drive eight writers across two hosts.

```sh
cargo test --locked --offline --test documents --test document_api --test teaching
# Supply AIV_TEST_DATABASE_URL for a disposable loopback PostgreSQL database.
cargo test --locked --test access_postgres web::related::documents:: -- --test-threads=1 --nocapture
# Optional routing comparison. Run separately when the machine is idle.
cargo test --locked --test access_postgres compare_routing_the_same_writers -- --ignored --test-threads=1 --nocapture
```

The routing exercise keeps both servers connected to one disposable PostgreSQL instance. Eight concurrent clients each update a different flow through the same editor identity. Every flow links to the same sheet. After a warm-up, route 256 edits per round to either one or both HTTP listeners. The order alternates across two groups of four rounds. The test verifies all final values and revisions, the exact number of new frames and the unchanged sheet, inbound links and project metadata after each round. It imposes no throughput threshold.

### Authoring exercise

The example's `documents` and `within` lines together take 68 bytes including newlines, 21 tokens with `o200k_base` or 19 with `cl100k_base`. Spelling out the three inferred fields takes the total to 117 bytes and 36 or 34 tokens. The existing list declarations and roles are common to both forms.

A separate author received fixed item types, access policy, vote and the draft document teaching card. The task allowed one attempt and 550 bytes for the web declaration. The author declared boards, labels and private drafts as roots, assigned cards and annotations to boards and enabled rooms on boards. The 399-byte declaration took 109 tokens with either tokenizer. The original card cost 310 and 304 tokens respectively. The compiler accepted the first submission. The submitted HTTP operation created a board, a card and an annotation referencing an existing label. A member read both the board and the reverse link. An editor could not list private drafts. The same submitted declaration and change body passed again after the host began deriving empty lists for the metadata vote. This replay is part of the same trial. Larger tasks, repair rates and total model cost remain unmeasured.
