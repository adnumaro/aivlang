# Collaborative rooms and concurrent edits

> **Frozen at 0.3.0-dev.15.** This chapter describes that version and gets no more changes. For the current version read [Related lists and documents](../guide/pages/lists-and-documents.md).

Use the [shared Aiv UI editor](ssr.md#edit-together) for server-rendered forms with live revision updates, shared cursors and a script-free fallback. This chapter covers live collection clients. The [room broker](../../packages/server/collaboration.hrl) uses one dedicated Aiv PostgreSQL connection per primary for [LISTEN](https://www.postgresql.org/docs/19/sql-listen.html). It resubscribes on reconnect. An authenticated notification triggers a refresh. The service rechecks grants and persisted state before returning data.

Two editors can open the same flow, see each other's cursors and change different fields of the same node concurrently. The host checks membership, enforces each field's type and runs the existing Aiv vote on the merged project. The author declares which records have rooms in one line under `[web]` in a [related collection service](related.md).

```toml
collaborate = ["flows", "scenes"]
```

The [example](../../examples/narrative/aiv.toml) needs no cursor handlers in application code. The compiler creates a room for each existing item in the selected lists. It also enables partial edits on every declared list containing fields beyond `id`, with the existing write rules. Omission leaves rooms and partial edits off. The list must be nonempty and contain unique, declared fields visible to editors or members. Shared rooms require `collection = true` and per-project grants. Private allocation, publication approvals and SQL projections are incompatible. Adding a room changes the access policy. Activate a matching directory. The related storage contract stays the same.

For a short authoring guide run `aivk teach --collaborate`. Check the normalized declaration with `aivk inspect examples/narrative --json` and generate the complete OpenAPI contract with `aivk inspect examples/narrative --web`.

The example below uses one revision for the whole project. With [independent documents](documents.md), a room tracks only the selected document's version. Send edits to its own `/changes` route and refresh just that document when its version advances.

## Try two editors

Run [the local trial](related.md#try-it-locally) through creation of the graph at version 2. Keep the development process running. Use the private owner, editor and member curl files printed by `aivk dev examples/narrative`. Subscribe with the member credential in another terminal. Repeat the command to reconnect after curl's development timeout.

```sh
curl -q --config "$member" --no-buffer "$url/flows/main/events"
```

With the same base URL, move the editor's cursor, then have the owner and editor submit independent edits using the same base. The third edit deliberately conflicts.

```sh
curl -q --config "$editor" "$url/flows/main/presence" --data '{"session":"tab1","cursor":{"x":120,"y":80}}'
curl -q --config "$owner" "$url/changes" --data '{
  "id":"rename","version":2,
  "changes":[{"collection":"nodes","edit":"a","set":{"text":"All aboard!"}}]
}'
curl -q --config "$editor" "$url/changes" --data '{
  "id":"narrate","version":2,
  "changes":[{"collection":"nodes","edit":"a","set":{"speaker":null}}]
}'
curl -q --config "$editor" "$url/changes" --data '{
  "id":"draft","version":2,
  "changes":[{"collection":"nodes","edit":"a","set":{"text":"Wait for me!"}}]
}'
curl -q --config "$member" "$url/nodes/a"
curl -q --config "$member" "$url/flows/main/presence"
curl -q --config "$editor" "$url/flows/main/presence" --data '{"session":"tab1","leave":true}'
```

The owner commits the new text at version 3. The editor clears the speaker at version 4 without erasing the text. The stale text change returns HTTP 409 with `{"error":"conflict","version":4}`. Reading the node returns both accepted changes. Presence and leave never advance the project revision.

## Edit concurrently

Send the project revision you actually read. Each `edit` identifies an existing item. Its `set` is a nonempty subset of complete typed fields except `id`. Null is a value only for a nullable field. Replacing a nested record requires its entire value. Every authorized mutation still validates the complete resulting graph and the Aiv business rules.

| Condition | Result |
| --- | --- |
| All changes are edits, every selected field has remained unchanged since the base, and the gap is 0–16 revisions | Apply the edits to the latest state under the existing PostgreSQL lock. Vote and commit once. |
| A touched field changed, even if later restored, or an item disappeared and was recreated | Return 409 with the current revision. Preserve every committed field. |
| An edit-only batch names an absent item or a future or older out-of-window version | Return 409. Fetch current state and reconcile. |
| A batch includes `put` or `remove` | Require the exact current revision. The existing strict conflict response is 403. |
| Permission denied, invalid operation shape, broken link or negative Aiv vote | Return 403. No partial commit. |

If a response is lost, resend the original request, including the original base and request ID. The sealed receipt binds the ordered intent and returns the actual committed version even after newer writes or a restart. A changed intent under a committed ID fails. After a conflict keep the draft, reload the affected items and reconcile before submitting a fresh request. Blindly changing the base could erase another author's work. A text field is one conflict unit. Character-level editing would require a separate text merge protocol.

## Presence and subscriptions

| Operation on `/projects/{key}/flows/{item}` | Semantics |
| --- | --- |
| `GET /presence` | Return the authorized project version, `self` and sorted active `peers`. Reading leaves the lease unchanged. |
| `POST /presence` with `{"session":"tab1","cursor":{"x":120,"y":80}}` | Join or renew a 15-second lease. Use integer canvas coordinates in ±1,000,000. Null hides the cursor while keeping presence active. |
| `POST /presence` with `{"session":"tab1","leave":true}` | Remove the current actor's tab. Other tabs remain present. |
| `GET /events` | Open an authenticated server-sent event stream. Each `snapshot` carries the same JSON shape as GET presence. The first snapshot reflects the current room. |

Every room reader may announce presence. Writing project data still requires the declared role. The server derives an opaque peer from the subject, grant epoch, namespace, parent, collection and item. Each user appears once with their latest active cursor. Ignore your own peer when rendering remote cursors. Use distinct literal item keys as optional session IDs for independent tabs. An omitted session uses the default slot. Send a heartbeat about every five seconds when idle and repeat the current presence after reconnecting.

Use an authenticated streaming HTTP client with the bearer header. A browser can use streaming fetch. Keep tokens out of URLs. Each event contains only the revision and roster. When the version advances, refetch the authorized view. The revision is shared by the whole project so unrelated edits can trigger a read. There is no replay queue for cursor movements. Keep pending local edits through reconnects.

## Execution and limits

The [runtime](../../packages/server/collaboration.hrl) uses one PostgreSQL LISTEN connection per host and primary and publishes authenticated encrypted notifications inside the existing database transaction. A rollback cancels delivery. Cursor announcements acquire a shared root lock to avoid racing a deletion. They neither write ledger rows nor run an application vote. Broker memory is ephemeral. A disconnected listener can miss notifications. Heartbeats repopulate the roster, and periodic authorized reads recover the durable revision. A grant epoch change isolates previous peers and closes old streams on refresh.

The host stamps each cursor with the relevant project or document revision at announcement. An older cursor remains visible only if the host received complete invalidations at every intervening revision. A gap, a deletion affecting more than 128 rooms or eviction from the bounded continuity cache can hide previously active peers until they renew. This prevents a recycled room ID from inheriting a stale cursor even when the listener missed the deletion. The live test disconnects just one host's LISTEN session, deletes and recreates the flow, then verifies a clean roster and a fresh movement after reconnection.

Each room with listeners gets one local BEAM relay. It combines movements over 40 ms, checks live authorization once per refresh, and fans out a common snapshot with each viewer's own identity. The relay rechecks roughly once per second while idle, including the existence of the item across skipped revisions. A gap above the history window closes the stream for a fresh read. Each socket has a separate process with at most one outstanding snapshot. Slow consumers can miss intermediate states. No idle stream occupies an HTTP acceptor or a PostgreSQL connection.

The prototype bounds a host to 128 streams, 1,024 cached rooms, 64 active peers per room and four current tabs per peer per room. A known local capacity limit can yield 503. Concurrent announcements on separate hosts can race these limits. Treat presence as best effort. A successful POST acknowledges publication, without a delivery guarantee. Clock synchronization matters for lease expiration. The project size and list limits in [related collections](related.md#operating-limits) still apply.

In aggregate mode, writes serialize by project. Each mutation seals a full project, and stale edits may authenticate up to 16 previous frames. A presence update and a room refresh each open an authorized project. Notification traffic reaches every host listening to the namespace. This implementation exercises multi-host correctness on loopback. With [independent documents](documents.md), each room follows its own document revision. With [project placement](shards.md), each host subscribes to every primary. A larger deployment still needs measured capacity under sustained load.

## Verification

The [delayed join test](../../tools/cli/tests/fixtures/room_join.escript) opens two rooms at revision 4 and delays an earlier reader from revision 2. A room that disappeared at revision 3 closes the delayed subscription. The continuously present room accepts the reader. A subscriber joining a newer relay after a gap must first check the intervening history.

[Offline contracts](../../tools/cli/tests/collaboration.rs) cover opt-in, compiler diagnostics, OpenAPI and storage compatibility. The [live suite](../../tools/cli/tests/access_postgres/collaboration.rs) covers simultaneous edits, retries after restart, role changes, revocation of a live stream, deletion and reuse, multiple tabs and expiry. The fanout exercise holds 24 distinct viewers in one room, moves a cursor three times and commits a change from another host. It checks every viewer, counts room refresh transactions and reports time through the last reader. This local exercise establishes functional behavior. Measure production latency separately.

```sh
cargo test --locked --offline --test collaboration --test related --test teaching
# Supply AIV_TEST_DATABASE_URL for a disposable loopback PostgreSQL database.
cargo test --locked --test access_postgres web::related::collaboration:: -- --test-threads=1 --nocapture
```

### Authoring exercise

The room declaration in the example costs 34 bytes including the newline, or 11 tokens with `o200k_base` and 10 with `cl100k_base`. In one separate trial a fresh agent received fixed record types, grants, application logic and the web and collaboration teaching cards. It had one attempt and 400 bytes to declare a workspace with boards, cards and private notes. It also supplied an edit for a card. The declaration took 252 bytes and 68 tokens with either tokenizer. The teaching cards cost 385 and 381 tokens respectively. The compiler and live service accepted the first submission with zero source repairs. The runner substituted the development project's key in the URL and retained the submitted body. The trial measures one configuration task. Total model cost and performance across larger applications remain unmeasured.
