# Move projects without restarting the service

> **Frozen at 0.3.0-dev.15.** This chapter describes that version and gets no more changes. For the current version read [Deployment](../guide/pages/deployment.md).

Use this preview for a new [document service](documents.md) with a fixed set of independent PostgreSQL primaries. One operator process balances projects. HTTP hosts continue accepting requests. A transfer can delay the project being moved. A database outage can make its projects unavailable.

## Enable it at deployment

Start with the [documents example](../../examples/documents/aiv.toml). Add these lines to its existing `[web]` section before creating any storage.

```toml
shards = ["east", "west"]
rebalance = true
```

[Deploy and activate](shards.md#deploy-and-verify) the same namespace and grant directory on both primaries. Run the application as usual. Give the controller the same restricted service connections, encryption key variable and protected absolute identity file. Use the command from the same Kit build as the hosts. Keep deployment credentials out of both processes.

```sh
bin/aivk teach --rebalance
bin/aivk audit workshop --postgres studio --active --deep --json
bin/aivk rebalance workshop --postgres studio
bin/aivk rebalance workshop --postgres studio --watch-seconds 30
```

Use either one pass or the watcher. The watcher runs immediately and waits 1–86,400 seconds between completed attempts. It opens fresh connections and rereads the directory on each pass. It retries an incomplete pass. Supervise the watcher separately from the listeners. An unavailable controller leaves confirmed owners serving. A release pending activation needs a new controller pass. After an interrupted pass use the **same namespace, approved directory and primary set**.

The compiler binds the movable profile to both the authorization policy and the storage proof. A fixed-placement binary cannot bypass its fences. Enabling this on an existing fixed database requires a separate data import. This release offers no in-place conversion of old fixed namespaces or online addition or removal of servers.

## What the planner decides

Every approved project key counts once, including a key whose metadata has yet to be created. Initial placement follows [rendezvous hashing](shards.md#declare-the-primaries). The [planner](../../packages/server/rebalance.hrl) divides the count by the number of primaries. It assigns spare slots to the busiest by count, breaking ties by primary name. It moves only the excess, selecting keys in lexical order. This minimizes moves for equally weighted projects. A second pass on an unchanged, balanced directory writes nothing.

For eight grants on east and none on west, the planner selects four. Growing, shrinking or reactivating the approved directory may change placement. Coordinate grant changes on every primary. A project absent from the directory has no serving grant and is outside the plan. Removing a grant never deletes history.

Each confirmed pass prints a JSON object with no project names. The [planner test](../../tools/cli/tests/fixtures/placement.escript) checks the minimal transfer count, balance and stability on a second pass for 2,275 starting assignments. It also checks cold routing through a chain of three logical owners and rejection of an alternative at the same generation.

| Field | Meaning |
|---|---|
| `projects`, `counts` | Number of grants and their confirmed final distribution |
| `moved`, `resumed` | Newly planned and previously interrupted transfers completed in this pass |
| `frames` | Project frames in warm snapshots checked this pass, including reused history |
| `journal` | Data pointers checked during catch-up, which may overlap the snapshot |
| `max_handoff_us` | Longest interval from requesting the final source lock through activation for a copy in this pass. An activation-only recovery reports zero. The initial intent lock and warm scan are separate. |

`placement` predicts the **initial** owner offline. With all service URLs and no `AIV_SHARD`, `audit --active --json` observes current `ownership.counts`, `projects` and `copying` under the membership locks. It refuses to certify an unowned project. The same observation enters cluster evidence. Add `--deep` to authenticate each local history. Physical row counts include retained copies, journals and control records.

## How writes cross the boundary

1. **Prepare.** The controller acquires a namespace planner lock. The old owner drains in-flight transactions for one project under an exclusive lock and records the next generation and destination. Each subsequent write appends a sealed list of its changed physical revisions in the same transaction. Reads continue.
2. **Copy.** The [transfer worker](../../packages/server/transfer.hrl) checks both histories in bounded batches. It checks revision continuity and the exact bytes of reused receipts, re-encrypts under the target key and verifies the returned frames. It includes metadata, deleted documents, catalogs and incoming references. A newly issued request can commit during this scan.
3. **Catch up.** The worker reads journal entries after the checkpoint taken before the source snapshot. It accepts overlapping entries only when the bytes match. After up to three warm passes it locks this project, verifies both generations again and drains the tail. It commits the destination as **staged**, still unable to serve.
4. **Release.** Only after confirming that commit can the source commit its **away** marker. If this step rolls back, the old owner continues journaling and the next pass verifies the staged prefix again.
5. **Activate.** The controller reads the committed release and activates the matching staged generation. It can repeat this check after a crash. A stale worker cannot consume a later generation. The old encrypted frames remain in the append-only history.

The [router](../../packages/server/shards.hrl) holds a shared project lock for the entire authorized transaction. A 4,096-slot local hint table can shorten the route. An [authenticated marker](../../packages/server/move.hrl) decides authority on each access. A host that cannot enter a transaction can search for a strictly newer confirmed owner. It never submits an action again after entering the transaction. Clients retry an uncertain commit with the original ID and exact payload.

Project lists lock membership in a fixed order on all primaries. They require one active owner per visible key. A gap causes a bounded retry. A missing primary cancels the whole page. [Room subscriptions](collaboration.md) for a moved project close on refresh. Reconnect for the current snapshot. Ephemeral cursors and peer IDs expire across a handoff.

## Operating limits and recovery

| Observation | Response |
|---|---|
| Source still active and recording a copy | Keep serving and retry the pass. Check target capacity and the history audit. |
| Committed release without activation | The affected key may return an opaque denial after bounded retries. Restore connectivity and resume. Other projects keep their owners. |
| Active primary lost | Restore that primary with its durable history. Never use an old copy as a backup writer. Running hosts may continue serving other owners. Startup requires every primary. |
| Grant mismatch, missing interior revision or conflicting prefix | Stop automatic retries if the fault persists. Inspect both histories, keys and policy epochs. Keep both copies until the discrepancy is resolved. |
| Restore, key rotation or server-set change | Stop the watcher and coordinate a separate maintenance window. Fence any other writable copies before restart. |

This uses local PostgreSQL [transaction locks](https://www.postgresql.org/docs/current/explicit-locking.html#ADVISORY-LOCKS) and [Read Committed snapshots](https://www.postgresql.org/docs/current/transaction-iso.html#XACT-READ-COMMITTED). Each declared ID needs exactly one durable writable primary. The protocol does not tolerate independently restored divergent primaries or a privileged operator rolling back the routing ledger. For remote primaries, configure [verified PostgreSQL TLS](transport.md#connect-to-a-postgresql-host) on the controller and every host. No replica promotion or distributed atomic commit is provided.

Warm transfer currently scans both complete encrypted ledgers per project. This avoids revealing project membership through an additional SQL index. A large unrelated history can increase copy time, and the worker limits a movement transaction to five minutes. Old frames and journal entries consume space. The planner ignores byte size, QPS and CPU load. A single busy project remains on one primary.

## Reproduce

Run `just moves-check` for [restart and return](../../tools/cli/tests/rebalance.rs), [invalid history](../../tools/cli/tests/transfer.rs) and [room](../../tools/cli/tests/move_rooms.rs) cases. Then run `just moves-bench west` and `just moves-bench east` separately. The [load harness](../../tools/cli/tests/shard_moves.rs) uses disposable servers, kills one PostgreSQL container and verifies every acknowledged edit after restart. See [measurements](evidence.md#online-project-moves).
