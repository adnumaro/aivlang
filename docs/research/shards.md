# Distribute projects across PostgreSQL servers

> **Frozen at 0.3.0-dev.15.** This chapter describes that version and gets no more changes. For the current version read [Deployment](../guide/pages/deployment.md).

Use `web.shards` when independent projects can live on different servers. The generated host selects a primary for each project. An edit, its vote, reference checks, receipt and room notification all use one PostgreSQL transaction there. Adding servers does not split a busy project.

## Declare the primaries

Add one line to the existing `[web]` section of a copy of the [documents example](../../examples/documents/aiv.toml).

```toml
shards = ["east", "west"]
```

This is fixed placement. To [move projects online](rebalance.md), also set `rebalance = true` before first deployment. For that profile the offline prediction below describes only the initial owner. The controller checks current ownership on the databases.

Choose 2–8 distinct, stable names matching `[a-z][a-z0-9_]{0,23}`. Omit the line to use a single server. Distribution requires [independent documents](documents.md). Aiv functions, HTTP paths, payloads, actor scopes and retry IDs stay unchanged. All service hosts must run the same checked contract.

For a project in `workshop` and namespace `studio`, inspect the layout and predict one placement offline.

```sh
bin/aivk inspect workshop --json
bin/aivk placement workshop --postgres studio --key harbour
bin/aivk placement workshop --postgres studio --key coast
```

The first report includes `web.distribution`. With these names and namespace, `harbour` goes to `east` and `coast` goes to `west`. The key is visible to shell history and process listings. Use a synthetic key when sharing output. Placement does not check whether the project exists or who can read it.

The [router](../../packages/server/shards.hrl) hashes the literal `aiv/shards/v1`, namespace, project key and candidate primary name, in that order. Join the four byte strings with one zero byte between each pair and no trailing separator. The largest SHA-256 digest in byte order wins, with the largest name in byte order breaking a tie. Every declared primary participates even when unavailable. Credentials, encryption key rotation and manifest ordering have no influence on placement. This rendezvous hash aims to distribute project **counts**. Project sizes and request rates can differ considerably.

## Deploy and verify

Use a fresh namespace with the same spelling on each PostgreSQL server. The [storage policy](storage.md) requires separate deployment and restricted service logins. Use the same checked service role name on each server. For [PostgreSQL over TLS](transport.md#connect-to-a-postgresql-host), set `AIV_PG_CA_FILE` for each process and give each primary its own DNS name matching its certificate. The single trust file must cover all primaries contacted by that process. Without a CA file, every connection must use loopback.

Set the configured key variable and an absolute `AIV_IDENTITY_FILE` privately. Use one key and the same approved directory bytes for the whole deployment. The file names the namespace and policy digest reported by this build and contains grants for all projects. See [directory activation](access.md#activate-a-directory).

| Process | Additional private environment |
| --- | --- |
| Deployment, grants or rotation | `AIV_SHARD` selects one declared primary. Set `AIV_ADMIN_DATABASE_URL` to its deployment connection. |
| Audit of one primary | Set `AIV_SHARD` and the matching restricted `AIV_DATABASE_URL`. |
| Cluster audit, evidence, service, authenticated pipe or [bundle](bundle.md) | Set `AIV_DATABASE_URL_EAST` and `AIV_DATABASE_URL_WEST` to the corresponding restricted connections. Every primary has its own uppercase suffix. |

For each primary, with its deployment environment selected, run these commands once. A fresh namespace starts disabled at grant epoch zero. `aivk deploy` needs a [declaration of private terms](terms.md#declare-the-terms) on the command.

```sh
bin/aivk deploy workshop --postgres studio
bin/aivk grants workshop --postgres studio --expect 0
```

Verify the whole deployment without `AIV_SHARD`. The Kit visits each primary and rechecks the grant bindings and epochs. Inspect the directory match and authenticated frame counts. Each history has its own observation time. For a maintenance check limited to one primary, select it explicitly. Live database checks in `evidence` cover the complete cluster.

```sh
bin/aivk audit workshop --postgres studio --active --deep --json
```

Start the host with the complete set of service connections and without deployment credentials.

```sh
bin/aivk serve workshop --postgres studio --port 8080
```

Each host opens a four-connection pool per primary plus one listener per primary when [rooms](collaboration.md) are enabled. The administrative selector cannot force this host to serve a subset. The normal single-server `dev` launcher cannot provision a distributed namespace.

## What happens during change or failure

- **Startup** checks all contracts before admitting requests. The storage shape and grant policy bind the sorted primary names and routing algorithm. The storage proof, frame keys and room channels also bind the particular primary name. A swapped or missing connection, reusing one database twice, a standby in recovery or a standalone build directed at a shard cannot serve this layout.
- **Project operations** use only the assigned primary and its current grant binding. If it becomes unavailable, affected operations fail with the existing opaque denial. Other primaries can continue serving their projects. Restore the original owner and retry the original intent and request ID after an uncertain commit.
- **Project lists** check the same local directory against every primary. Each server filters by role and supplies a bounded sorted page with authenticated lookahead. The host merges by project key, returning one cursor. A failed or stale primary cancels the entire page. Shared membership locks remain held across the nested reads until the final page is read. Project creation takes the corresponding exclusive lock on its own primary. Edits to documents bypass this lock. Successive pages are independent observations.
- **Revocation** takes effect per primary at its own grant commit. Disabling one server leaves other owners' grants in force. To revoke globally, disable on every primary using its observed epoch, confirm each result, distribute the replacement file and activate it everywhere. Keep traffic stopped during a cutover that must appear simultaneous. A file replacement alone cannot revoke another host.
- **Key rotation** also commits separately per primary. Stop hosts, retain backups and both keys, run [migration](storage.md) and deep audit per primary, then restart the matching build. Verify all epochs before opening traffic. Resolve any partial maintenance run per primary.
- **Changes to the server set** require a separate migration to fresh storage. Online moves work within a fixed set of servers in the opt-in profile. Operators must guarantee one authoritative writable database per declared name and fence old copies before a restore or promotion. Two independent copies of the same valid database can both satisfy the same proof.

## Reproduce the checks

Run `just standby-check` to stream a [physical standby](../../packages/postgres/standby.sh) with Docker. The test starts serving on the primaries, confirms that a new write reached the replica, then replaces one service URL with that replica. Startup, history verification, selected and cluster audits and cluster evidence must refuse the substitution. A successful check alone cannot detect two separately promoted writable copies of a primary.

From the repository root with Docker available, run `just shards-check`. The [launcher](../../packages/postgres/shards.sh) creates two disposable PostgreSQL 19 containers. The [tests](../../tools/cli/tests/shards.rs) compare predicted placement with physical writes, overlap project creation with pagination and check replay, cursors and revision streams across hosts. They also rotate the key on both servers, detect a frame copied between primaries and exercise stale grants and loss of one login.

One check holds an exclusive table lock on the east contract. It observes the blocked service process in `pg_locks`. The west write commits and its retry returns the same receipt while that process still waits. After release both writes replay without adding rows. This checks independent progress for these two projects. It establishes no general latency bound.

The [load comparison](../../tools/cli/tests/shard_load.rs) uses the same eight project IDs on a single server, evenly divided between two servers and concentrated on one of two servers. Run it separately with `just shards-bench`. Both servers share a machine in these checks. See [measurements](evidence.md#document-pages-and-placement) for the rotation order and outcomes.
