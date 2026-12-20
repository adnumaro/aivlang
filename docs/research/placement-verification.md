# Project placement verification across releases

This review covers the public placement protocol at dev.29, commit `a8e1c607c86e77f5f466b1d3fd22af3b145bf960`. The dev.30 candidate `3ea871474439642f6bbcc3699b5efb99dac94fd4` retains the router, handoff algorithm and room test fixture. Keep that protocol and its verified TLS support. The live results from this branch apply to the fixed-placement experiment at `cdd9f35` only.

## Keep the integrated protocol

Dev.29 binds 2–8 sorted primary names into the checked layout and uses rendezvous hashing. A current owner can supersede initial placement through a recorded handoff. The local experiment uses 2–16 names at deployment, modulo assignment and a different seal context. Both place a whole project together. The key derivation, database identities, configuration, operator commands and routing decisions differ. Never mix servers, sealed histories or configuration from the two profiles.

Preserve the following properties of dev.29.

- `runtime/shards.hrl:2–32` binds each database to its name and layout. `runtime/postgres.hrl:111–155` and `src/database.rs:507–526` also reject a primary connection in recovery. A valid standby may lag a revocation. The fixed-placement experiment alone does not provide this protection. Neither proof identifies two independently writable copies of a restored database.
- `runtime/shards.hrl:70–119` allows discovery only before entering the guarded operation, subject to a newer confirmed generation. Keep the distinction between an unreachable old owner and an uncertain commit. Never repeat an action internally after admission.
- `runtime/shards.hrl:121–205` checks ownership coverage and holds shared membership locks through the last page read. The experiment instead merges independently observed pages. Retain the stronger common membership interval and the page cancellation tests.
- `runtime/rebalance.hrl:137–215` and `runtime/move.hrl:33–95` journal concurrent writes, stage, release and activate. `runtime/collaboration.hrl:39–46` scopes rooms to the generation as well as the grant epoch. A moved client must reconnect and renew its cursor.

## Six local integration cases

Costs describe incremental work on the existing disposable fixture. Low means one additional assertion sequence or existing helper. Medium means a forced boundary, a second directory or new coordination. High means a change to the operational protocol.

| Experiment case | Existing dev.29 coverage | Additional check and cost |
| --- | --- | --- |
| Project pages, references and receipts | `tests/shards.rs:59–164` checks physical placement, pages, cross-host retries and a frame copied between primaries. `tests/rebalance.rs:92–158` checks handoff retries. | **Low.** Give two projects identical local IDs. Resolve a node speaker and scene pin only inside one project. Verify both inverse links, refusal to delete a referenced sheet and separate actors' receipts after the move. Included below. |
| Rooms, cursors and revocation | `tests/move_rooms.rs:68–111` closes the moved room, reopens it and disables the former owner. `tests/shards.rs:106–136` checks normal room activity per primary. | **Low.** Subscribe as the editor in two same-ID rooms. Disable the current owner, keep the unaffected room writable, then remove the editor and reject old receipts, presence and event reconnection after restart. Included below. |
| Startup identity and topology changes | `tests/shards.rs:138–232` covers swapped, missing and aliased connections, storage binding, key changes and authenticated history. `runtime/postgres/standby.sh` exercises standby substitution. | **Low.** Keep these stronger tests. Add a live binding-drift check that changes only a synthetic member's proof after startup, asserts paged reads fail, then restores it. |
| Independent progress while one primary blocks | `tests/shards.rs:237–377` exercises role loss, unavailable sessions and the page membership lock. `tests/shard_moves.rs:261–364` exercises a crash under load. | **Low.** Hold an exclusive contract lock on east, observe a queued writer, commit a west edit before releasing east. This tests blocking separately from connection failure. |
| Partial permission rollout and stale readers | `tests/shards.rs:264–295` changes the directory bytes on one primary. `tests/rebalance.rs:173–205` rejects a planner run with divergent directories. | **Medium.** Keep two hosts on distinct reviewed directories during a real role removal. Check local access, denied global pages, obsolete receipts and convergence. **High** for an optional coordinated rollout with resumable failure handling. |
| Interrupted rotation and recovery | `tests/shards.rs:210–232` rotates each node and restarts. `tests/transfer.rs` checks corrupted and incomplete histories. | **Low.** Pause after the first rotation. Require mixed-key cluster audit refusal, unchanged frames on the untouched primary, refusal by a stale host on the rotated one and successful replay after completion. |

## Isolated test contribution

The [two additional cases](../../tests/shards/continuity.rs) target the public dev.29 fixture. To attach them to that revision, retain this file under `tests/shards/` and include it from `tests/move_rooms.rs` beside its existing support module.

```rust
#[path = "shards/continuity.rs"]
mod continuity;
```

The existing `sh runtime/postgres/shards.sh moves` command includes the room suite. No manifest, runtime, permission or database change is required. The separate patch changes only the test module and its registration. It applied cleanly to the public dev.30 fixture in a scratch directory. Rust type checking and formatting passed. The two live handoff scenarios are pending on the integration branch.

## Coordination risks

The per-primary grant epochs in dev.29 may differ even when the approved directory is identical. In `tests/shards.rs:264–295` a global page succeeds after reactivating west alone. Keep this behavior. Requiring one common epoch, or requiring every rotation to disable the entire deployment, would break the existing operator contract. An optional controller would need to retain each observed epoch and the approved file until every member confirms the change. A partial failure must never be reported as a global revocation.

For any such controller, coordinate with the planner lock in `runtime/rebalance.hrl:31–50` and respect the existing migration fences. A west-to-east copy can acquire grant locks in the opposite order from a coordinator walking east to west. Exercise that interleaving under bounded timeouts before enabling concurrent maintenance. The experiment's operator lock number is already reserved for membership in dev.29. Do not copy it.

Finally, extend the interruption case in `tests/rebalance.rs:92–158` with a live editor. Keep the source stream valid during copying. During the released interval, require the stream to close, reject presence, and refuse a partial project page. After recovery require the latest committed revision and a fresh roster. This is a medium-cost extension because it reuses both the interruption and room fixtures.
