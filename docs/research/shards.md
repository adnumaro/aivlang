# Fixed project placement experiment

This branch explores deployment-only assignment. The integrated dev.29 implementation at `a8e1c60` uses `web.shards`, per-primary connections and optional live movement. Use that implementation for new deployments. The protocol, configuration and sealed histories below are specific to this experiment. Keep the two installations separate.

The [document example](../../examples/documents/aiv.toml) runs unchanged on one database or a fixed set of 2–16 PostgreSQL primaries. Keep the same Aiv types, business rules, HTTP requests, event streams and identity directory. Only the operator supplies the server list. A client cannot select a database.

Every project has one home. A flow, its nodes, a scene, their shared character sheet, the indexes of incoming references, request receipts and notifications all use that project's database. A link can target another document in the project. It cannot resolve through a different project even if the actor can read both.

## Try it with two disposable servers

With Docker, the PostgreSQL 19 Alpine image, OpenSSL and the Kit driver available, run the following from the repository root.

```sh
just driver
sh runtime/postgres/test-shards.sh
```

The [runner](../../runtime/postgres/test-shards.sh) starts two fresh loopback servers with independent credentials, uses synthetic data and cleans up both containers. It ignores supplied database URLs. The [HTTP tests](../../tests/access_postgres/shards.rs) observe which ledger receives each project, then use two Aiv hosts with different connection orders. The [operator tests](../../tests/access_postgres/shard_drift.rs) exercise lock contention, incompatible deployments, interrupted permission changes and key rotation.

## Configure a deployment

Choose a **fresh namespace** and a dedicated random storage key. Install the same restricted service role name on all primaries with different credentials. Follow the [storage requirements](storage.md) and [identity file rules](access.md). In the example the service role is `aiv_documents` and the storage key variable is `AIV_DOCUMENTS_KEY`. Never give a service the deployment login.

| Process | Environment variable | Used for |
| --- | --- | --- |
| Operator | `AIV_ADMIN_DATABASE_SHARDS` | `deploy`, `grants`, `migrate` |
| Service | `AIV_DATABASE_SHARDS` | `run`, `serve`, the packaged web host and `audit` |

Supply a JSON array of name and URL pairs, at most 65,536 bytes. This illustrative service configuration omits passwords. Inject the real values through a secret manager. Keep them out of source, arguments, diagnostics and the application manifest.

```json
[
  ["east", "postgresql://aiv_documents@127.0.0.1:5401/projects"],
  ["west", "postgresql://aiv_documents@127.0.0.1:5402/projects"]
]
```

Names match `[a-z][a-z0-9_]{0,40}`. Each name and database must be distinct. Use the same names with the matching administrative URLs in the operator process. Each process must omit the corresponding singular `AIV_DATABASE_URL` or `AIV_ADMIN_DATABASE_URL`. Existing single-database deployments keep those singular variables. The Kit accepts loopback PostgreSQL connections only. This exercise uses separate primaries on the same machine. Any transport to a remote primary and its authentication are the operator's responsibility.

Supply the reviewed directory through `AIV_IDENTITY_FILE`. The usual commands apply, with the appropriate environment in each process.

```sh
# Operator, once for the full set.
aivk deploy examples/documents --postgres workspace
aivk grants examples/documents --postgres workspace --expect 0

# Service credentials, with the same key and directory on every host.
aivk audit examples/documents --postgres workspace --active --deep --json
aivk serve examples/documents --postgres workspace --port 8080
```

Deployment validates every catalog before committing the first one. A retry can complete setup on matching, empty, never-activated members. Once activated, use `audit` to check a deployment. An audit requires agreement on the current grant epoch and digest. With `--deep` it authenticates each history and reports the total frame count in `history_rows` and the counts in sorted member order under `shards.history_rows`. A history frame can also be an index update.

## Placement and request handling

The [host](../../runtime/shards.hrl) sorts members by name. It selects a zero-based position by taking the first 64 bits of SHA-256, big-endian, modulo the number of members. The input is `aiv/projects/v1`, the namespace and the canonical project key, separated by zero bytes. This gives independent hosts the same result without a directory of placements. Key rotation, credential changes and configuration order leave placement stable. Distribution depends on the keys. A popular project still uses one primary.

The [storage binding](../../runtime/postgres.hrl) includes the placement version, full sorted roster and local name. Swapping endpoints between names, adding or removing a name, using the wrong encryption key or opening a shard as a standalone service fails the contract check. Reusing the same key, namespace and names on an unrelated installation would reproduce that binding. Keep a distinct key per installation. Never mix backups or provision an empty database as a substitute for a missing primary.

Every host opens a four-connection pool per shard. With rooms enabled it also opens one LISTEN connection per shard. Startup requires every database and subscription. Normal project reads, writes and room refreshes use one database and check its current binding and local grants. No other primary has to respond. An unavailable shard has no fallback. A transaction that loses its reply can be retried on another Aiv host with the same actor, request ID and intent.

The project list is the exception. The host checks the bearer, filters by role, groups authorized keys by destination, acquires grant locks in canonical order and requires the same active directory and epoch throughout. Each database returns at most the requested limit plus one authenticated metadata row. The host merges in project key order and computes one cursor. A missing or incompatible member fails the whole page. Independent databases have separate read snapshots. This is a keyset page over existing projects, without a global point-in-time snapshot.

### Permissions and collaboration

The [operator](../../src/db_policy/shards.rs) takes a session lock on each member before deployment, grant changes or key rotation. It preflights grant changes under exclusive contract locks. To replace active grants at epoch N it first drains authorized transactions and commits a disabled state at N in order. Only once every old grant is disabled can it publish the new directory at N+1. A successful disable also advances the epoch. A concurrent change must win the epoch check under the locks. A host with an obsolete identity file cannot use the new epoch, including to replay a receipt or refresh a stream.

Commits across servers are sequential. A failed operation can leave some projects unavailable. During an interrupted revocation, old permissions can still apply on members that have yet to disable them. Treat a revocation as confirmed only after the operation succeeds or an audit confirms the desired state. For emergency containment stop traffic until recovery. After interruption retain the reviewed file and original expected epoch. Check the audit, retry the same command if incomplete and verify again. If publication has begun, only the matching target can complete it. A completed change rejects reuse of the old epoch.

Room notifications use the same local transaction as the change and a shard-specific authenticated channel. The [room broker](../../runtime/collaboration.hrl) uses one subscription per primary with the existing per-host limits. Both hosts can edit a flow, coalesce compatible field edits and receive the same committed revision. Presence and cursors remain ephemeral. Heartbeats renew them. A missed notification is recovered through authorized refreshes of durable state.

### Operations and limits

- For key rotation, stop traffic, back up all databases and key material, verify the old histories and disable grants with the current epoch. Keep the old manifest and key. Use the usual `migrate --from` command with the new manifest and the complete administrator roster. Each primary converts its history in one local transaction. A retry verifies already converted histories and continues. Audit the entire set with the new key before reactivating and restarting hosts. Keep the same names.
- This is automatic assignment on a fixed set of primaries. Adding capacity by changing membership requires a separate data migration. There is no live rebalancing, database failover, cross-project transaction or automatic conversion of existing single-database histories.
- The [document limits](documents.md#operating-limits), [room limits](collaboration.md#execution-and-limits) and 1 MiB identity directory still apply. The namespace-wide project list, permission rollout and listener count grow with the number of primaries. Evaluate those costs under the intended load before expanding a deployment.
