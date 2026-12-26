# Recoverable follower notifications

> **Frozen at 0.3.0-dev.15.** This chapter describes that version and gets no more changes. For the current version read [Delivery and recovery](../guide/pages/delivery-and-recovery.md).

An operator can enable a private, durable in-app inbox for a [protected publication](access.md). The reader gets a notice for one chapter and one authenticated publication, including the reviewed revision and the committed revision. The application never sends to a third party. The [local dispatch marker](dispatch.md) remains a separate facility. A marker or a delivery count gives no reader access to this inbox.

## Enable the channel

Use one PostgreSQL 19 primary and one database for both schemas. Deploy the encrypted transaction project first. Its `[access]` policy must declare `publish` and `minimum`, with a member-readable publication field. The [review example](../../examples/review/aiv.toml) uses `status`. SQL exposure through `Exp` is optional. Shards are unsupported.

Use the server Kit with its [embedded PostgreSQL client](../../packages/postgres/README.md). Build it locally with `just kit`. Create a dedicated, unprivileged PostgreSQL login for the receiver. It must have no other application privileges, role memberships, database ownership or schema creation rights. Use three different logins. Supply only the required environment variables to each trusted command.

| Operation | Connection variables | Authority |
|---|---|---|
| `install`, `follow`, `unfollow` | `AIV_ADMIN_DATABASE_URL` | The ledger schema owner authorizes the channel and each subscription. |
| `deliver`, `status`, `receipt` | `AIV_DATABASE_URL` and `AIV_FOLLOWERS_DATABASE_URL` | The ledger service authenticates history. The receiver can read its own schema and append inbox rows. |

All six operations need the ledger key named by the manifest and an independent `AIV_FOLLOWERS_KEY` containing 32 random bytes encoded as 64 hex digits. Keep these, the URLs and all bearer tokens outside the repository. Use the same host, port and database for both runtime URLs. Use the [verified transport](transport.md) for a non-loopback host. Do not route either connection to a replica.

```sh
aivk dispatch PROJECT --postgres NS --followers install --receiver ROLE
aivk dispatch PROJECT --postgres NS --followers follow
aivk dispatch PROJECT --postgres NS --followers unfollow
aivk dispatch PROJECT --postgres NS --followers status
aivk dispatch PROJECT --postgres NS --followers deliver
aivk dispatch PROJECT --postgres NS --followers receipt
```

The commands above show the interface. Replace `PROJECT`, `NS` and `ROLE` with the checked project, ledger namespace and existing receiver login. Install once. Repeating installation cannot reset subscriptions or replace the binding. Keep the administration commands behind an authenticated operator boundary.

## Give a follower access

Installation authorizes the limited disclosure of publication status, revision numbers and an opaque publication reference. An operator must verify the requester's identity, consent and right to receive a chapter notice before recording a follow. Followers have no SQL credentials. The application invokes `receipt` on their behalf. This capability is independent of the editor and member directory. It grants no access to the chapter text or other recipients.

Issue a separate, non-reassigned random bearer per recipient. Encode 32 random bytes as 64 lowercase hex characters. Give the token only to its holder. Register the lowercase hex SHA-256 digest of the **ASCII token string**. The registration digest cannot retrieve the notice.

Send one JSON object on standard input and close the stream, up to 1,024 bytes. These examples use placeholders. Keep tokens out of process arguments, files, shell history and request logs.

| Command | Standard input |
|---|---|
| `follow` or `unfollow` | `{"chapter":"k","recipient":"<registration digest>"}` |
| `receipt` | `{"chapter":"k","token":"<private bearer>"}` |

A repeated follow keeps the original join boundary. The `changed` flag records whether a membership changed. A well-formed lookup without a matching delivery returns only `{"ok":true,"delivered":false}`. A successful lookup has this shape.

```json
{"ok":true,"delivered":true,"status":"Published","reviewed":1,"revision":2,"publication":"<opaque publication reference>"}
```

A bearer can still read notices already accepted before a withdrawal. The operator must protect that capability for the lifetime of those notices. There is no bearer replacement or recall protocol here. The inbox retains keyed chapter and recipient references, subscription revision boundaries, the publication reference, a revision and an authentication code. Those references allow correlation within the channel. The ledger contains no follower identities. The database client receives only a digest of the bearer.

## Order publication, withdrawal and acceptance

1. The [protected writer](../../packages/server/access.hrl) seals the publication field inside the authenticated frame after the editor, reviews, previous draft and vote pass. The frame itself establishes the obligation. Publication needs no receiver connection. An aborted write creates no obligation.
2. Subscription changes share the writer's keyed chapter lock. A fresh read after acquiring it gives the last committed revision, including a publication that completed while registration waited. The [Aiv policy](../../tools/cli/src/dispatch/followers.rs) selects intervals that started before the published revision and remained active through it. A later withdrawal suppresses an unaccepted notice. Rejoining starts a new interval and cannot reopen the old obligation.
3. The [dispatcher](../../packages/server/followers.hrl) authenticates a complete ordered snapshot, checks revision continuity and projections, and requires a marked terminal transition from `Draft` to `Published`. The actor must change and the rest of the reviewed value must be equal. The publication reference authenticates the exact original frame bytes under a key specific to this channel. Changing the quorum or rotating the ledger key preserves existing references.
4. Senders serialize per namespace. A second barrier orders subscription changes against durable acceptance. A withdrawal that commits first wins. If the receiver commits first, its notice stands. The [receiver](../../packages/server/followers_schema.hrl) enforces uniqueness per publication and recipient and per chapter and recipient. Each receipt binds the chapter, recipient, event and revision. A retry verifies existing rows, including their authentication codes, and inserts only eligible missing notices.

Run `deliver` periodically and after an outage. `status` performs the same checks without writing. Both return `matched` publications, `pending` recipients, `withdrawn` recipients, `sent` accepted notices and `inserted` new notices in this invocation. The totals exclude subscriptions closed before publication and those opened too late. `sent` means durable acceptance, independent of whether the person has opened the notice.

A delivery reads its new rows back after commit. `Q502` means completion was not confirmed. Restore availability, check login permissions, keys and bindings, then use `status` and retry `deliver`. A crash before commit rolls the batch back. A lost acknowledgement after commit leaves the signed notices available for reconciliation. Leave the original keys and rows intact.

## Upgrade and recovery limits

The channel rejects a history that cannot prove a publication intent. A `Published` value without the sealed `publication` field could have been written as ordinary data. The host refuses publication replay for such a row. Installation and reconciliation reject an ambiguous history, a mismatched field or further edits after publication. Never infer approval from the current directory or add markers to existing data. Use a fresh namespace when the intent cannot be established.

**Upgrading from a version before 0.2.0.** Drain writers and resolve outstanding publication replies first. Older drafts and frames stay readable and can be re-encrypted. Leave room for the sealed `publication` field within the 1 MiB frame.

Back up and restore `aiv_tx_NS` and `aiv_followers_NS` together at the same consistent point, including grants and the corresponding keys. Protect the owner and the backups. Restoring one side alone or rolling both back can lose evidence of withdrawals or deliveries. The follower key has no online rotation path. The receiver can be unavailable independently of publication. A primary outage affects both.

Each scan reads the full ledger, keeps one opaque tuple per publication, and loads one chapter's subscription history at a time. Delivery uses one receiver transaction and holds the subscription barrier through acceptance. The [receiver](../../packages/server/followers.hrl) sets a 60-second transaction timeout. Lock waits, connection failures and individual queries can fail earlier. Startup and post-commit checks add time. A history or audience that cannot fit a transaction needs a different batching strategy. No background process runs automatically.

## Reproduce the evidence

Use an isolated, disposable local PostgreSQL 19 database with a generated account capable of creating test logins. Supply `AIV_TEST_DATABASE_URL` as described in the [test setup](../../README.md), then run the classified database tests.

```sh
cargo test --locked --offline -p aivlang --test dispatch followers -- --test-threads=2
```

The [audience checks](../../tools/cli/tests/dispatch/followers.rs) compare real operator responses and recipient lookups using Aiv oracles. They exercise a denied quorum, rollback, a waiting registration, a disabled receiver during publication, concurrent delivery, permission drift, profile changes, rotation and a damaged projection. The [recovery checks](../../tools/cli/tests/dispatch/follower_recovery.rs) observe actual lock waiters and terminate the isolated receiver session before the insert or during the post-commit acknowledgement. They also cover withdrawal, rejoining and a corrupted receipt.

These are public synthetic cases. The first local build exposed a hex formatting mismatch. The first oracle run rejected lowercase booleans. The corrected checks use canonical booleans. No independent or reserved acceptance cases were used.

## Reconnect two senders for three chapters

The [concurrent delivery test](../../tools/cli/tests/dispatch/followers/concurrent.rs) uses four synthetic readers and one receiver login. Each chapter has two eligible readers. Two publications have the same committed revision. Counts alone would miss a notice delivered to the wrong reader or assigned to the wrong publication.

| Chapter | Reviewed → committed | Expected inboxes | Boundary exercised |
|---|---|---|---|
| `k` | 1 → 2 | Ash, Bea | Ash leaves after acceptance. The original notice remains. |
| `east` | 2 → 3 | Ash, Dee | Bea leaves before publication. Cy leaves and rejoins before recovery. |
| `west` | 1 → 2 | Bea, Cy | Bea joins during the outage. Ash leaves before delivery. Dee joins too late. |

The test holds the inbox insert for `east`, disables new receiver logins and terminates the blocked PostgreSQL session. A fresh delivery attempt also fails. The application still publishes `west` and records subscription changes. Restoring the login allows two new `deliver` processes to compete. The test observes one PostgreSQL session waiting to insert and the other waiting on the first session's namespace lock before it releases the insert.

A separate [OTP reader](../../tools/cli/tests/dispatch/followers/readback.escript) opens the authenticated ledger frames with the storage codec. It derives publication references from the original bytes and recipient references from the fixture's registration digests. The [Aiv oracle](../../tools/cli/tests/dispatch/followers/concurrent.aivl) compares those references with all twelve chapter and bearer lookups and their physical inbox rows. It must also reject four altered copies of the observations containing a same-revision swap, a duplicate, an omission and a receipt disclosed to another reader.

**What the test requires.** Two notices survive the outage. Four are pending and two have been withdrawn. One process inserts four rows and the other inserts zero. The retry leaves all six rows unchanged, including their proofs and PostgreSQL insertion transaction IDs. Each expected pair has one notice and the six other pairs return no notice. A request combining Bea's token with Ash's registration digest fails. The oracle rejects all four altered observations.

To isolate this case, use the same local setup and run `cargo test --locked --offline -p aivlang --test dispatch followers::concurrent::`. Cargo's `--offline` uses cached dependencies. The test still requires PostgreSQL and stays outside `just offline`.

The first oracle check failed with `P007` because a single expression started below its equation header. Moving the expression onto the header fixed the syntax. The initial run exercised a refused login. The strengthened case also interrupts an established connection. It uses fresh processes for recovery on the same primary. It does not simulate failover.
