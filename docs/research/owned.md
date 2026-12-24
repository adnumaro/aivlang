# Private collections per owner

> **Frozen at 0.3.0-dev.15.** This chapter describes that version and gets no more changes. For the current version read [Access and roles](../guide/pages/access-and-roles.md).

Use a fresh PostgreSQL namespace. Set both options in the existing web section, in either manifest form. The integer is the maximum number of records per owner.

```toml
[web]
service = "task"
base = "/tasks"
collection = true
owned = 8
queries = ["estimate"]
```

Omitting `owned` keeps the per-record directory and routes. The private mode requires an explicit quota from 1 to 64 and a guarded, encrypted service. Publication, approval quorums and plaintext SQL projections are unavailable. The mode and quota belong to the storage contract as well as the access policy. Changing either requires a fresh namespace. A route-only change requires a matching directory activation and preserves the storage format.

## Provision a subject once

The operator assigns each owner a permanent random 32-byte subject encoded as 64 lowercase hex characters, independent of the bearer token. Keep the mapping private and never reassign or recycle a subject. The operator is responsible for randomness and identity verification. Reassigning a subject would give its new holder the original history and retry rights.

```json
{
  "namespace": "workshop",
  "policy": "<access.policy from aivk inspect PROJECT --json>",
  "tokens": {"<sha256 of the bearer text>": "<subject>"},
  "owners": ["<subject>"]
}
```

Use the [directory activation protocol](access.md#activate-a-directory) with a private file. Replace all placeholders. Each subject must be present in the unique owner list and have a matching bearer to act. A known token alone grants nothing. There are no wildcard grants or per-record entries. Rotate credentials by binding a new digest to the same subject. Remove a token or owner and activate the change to revoke access, including receipt recovery.

## Create, read and recover

For a disposable trial, run `aivk new workshop --web`, add `collection = true` and `owned = 8` inside the generated `[web]` section, then run `aivk dev workshop`. The readiness line supplies the collection URL and the paths of two private curl configurations, `owner` and `second_owner`. Each has its own empty collection. The ordinary starter still uses `/tasks/demo` and the owner and member credentials. Use the actual URL and file path from the running trial for the shell variables below.

```sh
curl -q --config "$owner" "$url" --data '{"id":"create-1","value":{"title":"First","status":"Open","effort":9,"notes":"Private"}}'
curl -q --config "$owner" "$url?limit=1"
curl -q --config "$second_owner" "$url"
```

| Request | Contract |
|---|---|
| `POST /tasks` | Send exactly `id` and `value`, without query parameters. The host chooses the first free slot and calls the existing Aiv vote with its key and no previous record. On success HTTP 200 returns `commit: true`, the original ID, the assigned key and version 1. |
| `GET /tasks` | The [collection cursor](collection.md) covers only this caller's existing records in slot order. No future key, count of free slots or record value appears. |
| `GET /tasks/{key}` | Only the owner can read the complete record. An unused slot in the caller's own range returns 404. Another owner's key returns 403 regardless of existence. |
| `PUT /tasks/{key}` | Send `id`, a positive current `version` and the complete `value`. Existing records can be updated under the Aiv rule. Neither a keyed PUT nor the authenticated pipe can allocate a slot. |
| `POST /tasks/{key}/estimate` | Explicitly declared queries still see only their checked member-field projection, even for an owner. Field labels grant no other subject access. |

Request IDs share one scope for all creates and updates by a given subject in a namespace. Retry the same ID with the same operation and value to recover the original receipt, including after a later update, restart, credential replacement, seal rotation or exhaustion of the quota. Another subject can independently use the same ID. Reuse for a different operation, key, revision or value is denied. A failed vote consumes neither a slot nor an ID. A new ID after a lost response can create a second record.

An invalid POST request ID or unexpected top-level field yields 400. Later checks, including invalid domain values and an invalid PUT version in an otherwise complete envelope, can produce the same opaque 403 denial as invalid credentials, revoked access, conflicts, quota exhaustion, failed votes and unavailable grants. Review the [generated OpenAPI](../../tools/cli/src/web/openapi.rs) with `aivk inspect workshop --web`. Keep the listener on loopback for local trials.

## Transaction and limits

The [host](../../packages/server/owned.hrl) resolves a live token and then checks its subject against the approved owner set. It derives an opaque prefix from the namespace and subject. A key consists of 64 lowercase hex characters, a dot and a two-digit slot from `01` to the configured quota. Keys are stable across token and encryption-key rotations. They disclose a common prefix and slot number to anyone who can see the URL. Possession of a key gives no authority. The caller cannot choose a prefix or override a slot.

The same [guarded transaction](../../packages/server/access.hrl) locks the active directory contract, scopes the request ID to the subject and rechecks the directory before commit. For creation, the existing PostgreSQL lock pair covers the request ID followed by the bare owner prefix. This prefix cannot be used as a record key. After waiting, the host checks for an authenticated receipt before probing the bounded list of keyed slot indexes in a fresh statement. Only a new request reaches the Aiv vote. No new table, allocator process or mutable identity file is needed to create records.

There is no signup, sharing, transfer, deletion, slot recycling or in-place quota change. The quota counts records, with no cap on revisions or total storage. Revocation does not erase history or recall data already returned. Subjects removed from the directory retain their stored records if later restored. Directory validation is bounded by the existing 1 MiB file limit. Secret distribution, protection of backups, rate limits and public transport remain operator responsibilities.

## Verification

The [compiler tests](../../tools/cli/tests/web_service.rs) check both forms, closed schemas and rejected combinations. [Two listeners](../../tools/cli/tests/access_postgres/owned.rs) compete for the same receipt and the final slot, with independent checks of SQL rows and the lock queue. They also exercise revocation while an insert or retry is blocked, restarts and the pipe boundary. [Storage tests](../../tools/cli/tests/access_postgres/owned_storage.rs) exercise a shared request ID across owners, incompatible bindings, a route change, stale grants and seal rotation. The [development test](../../tools/cli/tests/dev_web.rs) runs both starter modes through the linked service.

```sh
cargo test --locked --offline --test web_service --test web --test access_offline
# Set AIV_TEST_DATABASE_URL to a disposable loopback PostgreSQL database.
cargo test --locked --test access_postgres web:: -- --test-threads=1
# The development launcher provisions its own disposable Docker cluster.
cargo test --locked --test dev_web -- --ignored --test-threads=1
```
