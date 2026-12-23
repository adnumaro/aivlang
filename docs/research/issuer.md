# Current publication approvals

The optional [issuer](../../packages/postgres/src/bin/aiv-issuer/main.rs) owns the current decision for one protected publication namespace on one writable PostgreSQL 19 primary. The issuer runs outside the host. A deployment operator separately enables an exact directory. Both decisions must hold for every draft, read, publication and receipt replay. The existing [local directory](access.md#activate-a-directory) remains the default.

## Enroll a new namespace

Build the issuer separately using stable Rust. In a kit with the `just issuer` recipe, use `bin/operator/aiv-issuer`. The following commands build and select the source checkout binary.

```sh
cargo build --locked -p aiv-postgres --bin aiv-issuer
issuer="$PWD/target/debug/aiv-issuer"
```

Follow [the review setup](access.md#prepare-the-identity-file) with the original Aiv application and quorum. Reserve three separate database logins for deployment, the service and the issuer. Provision the issuer as an unprivileged `LOGIN NOINHERIT` role without role memberships, database creation rights, replication, bypass privileges or access to the ledger. Give the service no access to the issuer registry. Only the issuer process and its trusted operator receive `AIV_ISSUER_DATABASE_URL`. Use the same primary and database for all three clients. Only loopback permits plaintext. For a remote primary supply `AIV_PG_CA_FILE` and the verified DNS name.

Use the deployment login and ledger key in the operator environment. The following example reserves issuer login `review_issuer` for a fresh namespace named `chapters`. `aivk deploy` needs a [declaration of private terms](terms.md#declare-the-terms) on the command.

```sh
AIV_ISSUER_ROLE=review_issuer bin/aivk deploy examples/review --postgres chapters
```

This choice is fixed at creation. Repeating deployment requires the same selection. An existing local namespace cannot be converted, even at epoch zero. A change to the subject format after a transfer could let a draft's original author count as a second person. The [deployment policy](../../packages/postgres/src/policy/issuer.rs) rejects a second namespace using the same issuer login. The first issue requires an empty ledger, epoch zero and an empty grant digest. Disabling grants before enrollment consumes that opportunity. Disabling after enrollment preserves the mode, serial and identity history. Use a fresh namespace for this profile. Shards, access upgrades, dry runs and policies without publication are excluded.

## Stage and enable

Keep the directory outside the checkout. Use the same approved policy digest, namespace, token hashes and record grants as in the local example. Add exactly one top-level member called `issuer`. This example binds the owner, editor, reader and second reviewer.

```json
{
  "id": "review_issuer",
  "serial": 1,
  "subjects": {
    "alice": "person1",
    "bob": "person2",
    "reader": "person3",
    "cam": "person4"
  }
}
```

The issuer ID equals the reserved login. References in the token map, owner, members, editors and approvals use the left-hand subjects. Every reference must resolve. The right-hand values are distinct, durable person IDs from the trusted issuer. Use 1–64 ASCII letters, digits, underscores or hyphens for subjects, person IDs and record keys. Keep the directory within 1 MiB. Duplicate keys are invalid.

The [registry](../../packages/postgres/src/bin/aiv-issuer/registry.rs) records fingerprints of bindings. It rejects reassignment of a subject, a second subject for the same person and transfer of a credential. Omitting an existing subject or token from a successful issue retires it permanently, including after process restart. Retain all continuing people in `subjects` even if temporarily ineligible to review. Rotate a credential by omitting the previous digest and adding a fresh one for the same subject. A namespace-wide revocation suspends the directory without retiring everyone. The host scopes authorship and receipts to the issuer and subject, independently of the current credential. It still checks the exact revision and counts distinct eligible editors excluding both the current owner and the stored author.

Keep `AIV_IDENTITY_FILE` at an absolute path in a trusted directory owned by the service UID with mode `0700`. Use a single-link regular file with mode `0600` and atomic replacement. Keep the path short enough for the platform's Unix socket limit including the `.issuer` suffix. The issuer and host use the same local UID on macOS or Linux. Isolate processes and credentials from the application author.

Run the following in the issuer environment. Supply the reviewed bytes on standard input and run the second command under supervision. A successful issue prints the new serial. The server prints `ready` after binding the endpoint.

```sh
"$issuer" issue chapters < "$AIV_IDENTITY_FILE"
"$issuer" serve chapters "$AIV_IDENTITY_FILE.issuer"
```

The socket is private (`0600`). The [listener](../../packages/postgres/src/bin/aiv-issuer/socket.rs) checks the connecting UID and never replaces an existing path. After a crash verify that the process is gone and the path is its socket before removing it. Restarting the process leaves the database registry intact.

In the deployment environment, activate identical bytes using the local grant epoch. In the service environment, use only the service login, ledger key and directory. Start either the CLI host or the packaged service built from the same sources.

```sh
# Deployment environment
bin/aivk grants examples/review --postgres chapters --expect 0

# Service environment
bin/aivk serve examples/review --postgres chapters --port 0
# Alternatively, after building with bin/aivk bundle examples/review --out "$out"
escript "$out/app.escript" --postgres chapters --port 0
```

For an immediate suspension run `"$issuer" revoke chapters 1` in the issuer environment. This compares the expected serial and commits serial 2 with no enabled digest. Both hosts now deny even if local grants are still enabled. To resume, issue serial 3 with current approvals, distribute those exact bytes and use `grants --expect 1` if the local epoch is still 1. An issue can also replace a current decision directly at its next serial. A stale serial fails. On an uncertain reply, have the trusted operator reconcile the registry serial and local grant epoch before retrying. During an outage the operator can still disable local grants.

## Revocation boundary

The [service transaction](../../packages/server/postgres.hrl) takes a shared transaction advisory lock for the namespace, then the contract read lock. Every issuer change takes the exclusive advisory lock before reading current state. Operator activation and disable join the shared side before locking the contract for update. All locks last through transaction end.

- A writer holding the shared lock can finish first. A successful revocation cannot commit ahead of that writer. A request queued behind the revoker sees the next decision, even if it read its file earlier.
- The cutoff is the issuer's database commit. A signal delayed before reaching that primary has no effect yet. HTTP reply order does not establish commit order. A lost reply can leave a committed result.
- The [host](../../packages/server/access.hrl) challenges the issuer before the operation and again after the vote, SQL waits and final file check. Each fresh nonce binds the namespace, serial and exact directory hash. The service verifies the live backend's challenge lock under the pinned login on its own database. A socket name or a copied PID cannot authorize a request. Both confirmations use the same stream. A missing, slow or disconnected issuer causes an opaque denial and rollback. Loss after the final confirmation can still let that already authorized transaction finish first.
- The primary enforces a 2 s transaction timeout and a 1.5 s statement timeout on issued service operations. The socket connect and each host send or receive have a 300 ms limit. The listener admits at most eight simultaneous clients and bounds each input read to 2 s. Issuer changes use a 4 s lock timeout. Timeouts fail closed. These limits exclude process startup, delivery of an external signal and recovery of an unavailable database.

The authority trusts the issuer to identify actual people and attest their reviews. A trusted operator controls deployment, database permissions and recovery. Preserve the registry, tombstones, schema marker and ledger together, without rolling back a committed revocation. Fingerprints reveal equality. Protect them accordingly. The guarantee covers one database and the supported processes. It cannot detect a malicious issuer inventing two person IDs, a privileged database rewrite or divergent primaries. `audit --active` compares the local enabled directory with the operator binding. It does not certify issuer availability or current approval.

## Reproduce the public check

Use an isolated, disposable PostgreSQL 19 primary on loopback. Supply `AIV_TEST_DATABASE_URL` through the test runner with permissions to create and remove test schemas and logins. Use the same Cargo target directory for both commands. The [ignored tests](../../tools/cli/tests/access_postgres/issuer.rs) require sockets, PostgreSQL and the standalone issuer. They are excluded from offline checks.

```sh
cargo build --locked --offline -p aiv-postgres --bin aiv-issuer
AIV_TEST_ISSUER="$PWD/target/debug/aiv-issuer" \
  cargo test --locked --offline -p aivlang --test access_postgres -- \
  --ignored issuer:: --skip issuer::load:: --test-threads=1 --nocapture
```

For the additional [peer check](../../packages/postgres/src/bin/aiv-issuer/peer.rs), run `cargo test --locked --offline -p aiv-postgres --bin aiv-issuer -- --ignored reject_another_uid` only inside an isolated Linux test container as root with permission to switch UID and GID. It deliberately allows filesystem access and verifies rejection of UID 65534 by the kernel peer check.

### Observations

One local run with PostgreSQL 19.0 in Docker, a CLI host and an independent packaged host passed both tests. The tests observe lock queues through PostgreSQL, kill the issuer while an insert is blocked, exercise a silent listener and a false responder, change socket and directory permissions, restart after retirement and test both revocation orders. They reject duplicate reviews, stale revisions, an original author's vote after transfer, a retired subject or credential, an old serial and conversion in either direction. A deep audit found seven frames after five drafts, two publications and an authorized receipt replay.

| Local observation | Elapsed |
|---|---:|
| Revocation without contention | 46.8 ms |
| Writer ordered before revocation | 66.7 ms to revoke |
| Revoker ordered before writer | 86.6 ms to revoke |
| Silent issuer | 310.5 ms to denial |
| Blocked insert | 1,551.9 ms to denial |
| New issue after revocation | 54.6 ms |
| Local grant activation | 1,114.9 ms |

The issue, activation and revocation measurements include command startup. Two clients per host read the same document eight times each. For the second burst, a test lock delayed reactivation of identical bytes until a read queued behind it. The measured median and p95 were 47.1 and 54.3 ms without that barrier, then 47.2 and 84.5 ms with activation. These 32 observations per burst describe a controlled queue on one machine. They give no production latency guarantee.

An earlier design let a previously local ledger acquire qualified subjects. Review identified the transfer ambiguity and the final design pins the mode at creation. The first false-responder test inherited a nonblocking descriptor on macOS and failed with `WouldBlock`. The fixture now switches the accepted stream to bounded blocking reads. The Linux peer module also passed in a separate offline container with the cached libc dependency. Independent acceptance with an externally controlled issuer, approved policy and reserved cases remains open.

## Publication under contention

Run `just issuer-load` for the isolated contention trial on a disposable primary. The shorter `just publication-check` skips this measurement. The initial wrapper split the nested Rust filter at the last colon and selected a nonexistent Cargo target. Splitting at the first separator preserves the full module path.

The [bounded load test](../../tools/cli/tests/access_postgres/issuer/load.rs) runs the same review program in two processes, `aivk serve` and a packaged `app.escript`. Both use one external issuer and one disposable PostgreSQL 19 primary. Run it from the workspace root with the issuer binary and loopback test URL prepared as above. It is ignored by default and excluded from `just offline`.

```sh
AIV_TEST_ISSUER="$PWD/target/debug/aiv-issuer" \
  cargo test --locked --offline -p aivlang --test access_postgres -- \
  --ignored --exact issuer::load::publication_cutoff_under_load --test-threads=1 --nocapture
```

The fixture prepares 84 distinct drafts with two eligible approvals each. Each burst starts four clients together, two per host. The revocation exercise overlaps two such bursts. The same keys and request IDs are retried after recovery. Setup writes and administrative commands are excluded from the HTTP samples.

1. With serial 1 enabled, hold four inserts at a ledger table lock. Wait until PostgreSQL shows the revoker blocked by all four writers and four more requests blocked by the revoker. Release the table lock. The first four can commit before serial 2 takes effect. Every request behind the revoker must be denied. An unchanged local grant must also fail once serial 3 is issued, until the operator activates those bytes.
2. With serial 3 enabled, stop the issuer process while four more inserts are blocked. Release the table lock. These requests must roll back and new requests must fail closed. Issue serial 4, restart the listener and check that the stale file still fails. Activate the new bytes and retry the interrupted and disconnected requests.

The test reports one JSON line per phase. An acceptance requires the exact revision 2 receipt. A denial requires HTTP 403 with the opaque denial body. A transport failure, malformed reply or other response counts as a failure. Any unexpected result fails the test. It checks row counts between phases, requires revisions 1 and 2 for every key and runs `audit --deep --active`. The order of HTTP replies does not determine the cutoff.

### Measured run

A focused local run on PostgreSQL 19.0 in Docker recorded the following HTTP durations in milliseconds. Percentiles use nearest ranks. The total includes all timed attempts, including denials.

| Phase | Accepted | Denied | Failed | p50 ms | p95 ms |
|---|---:|---:|---:|---:|---:|
| Serial 1 active | 24 | 0 | 0 | 98.9 | 172.9 |
| Ahead of revoker | 4 | 0 | 0 | 141.5 | 141.7 |
| Behind revoker | 0 | 4 | 0 | 99.5 | 102.4 |
| Serial 2 revoked | 0 | 24 | 0 | 71.1 | 130.1 |
| Stale copy at serial 3 | 0 | 4 | 0 | 47.4 | 48.8 |
| Serial 3 activated | 28 | 0 | 0 | 75.8 | 141.6 |
| Interrupted in flight | 0 | 4 | 0 | 75.8 | 75.8 |
| Issuer disconnected | 0 | 24 | 0 | 6.4 | 9.0 |
| Stale copy at serial 4 | 0 | 4 | 0 | 49.1 | 57.0 |
| Serial 4 activated | 28 | 0 | 0 | 88.1 | 131.2 |
| **148 attempts** | **84** | **64** | **0** | **75.8** | **141.9** |

The test samples `pg_locks.waitstart` against the database clock before releasing each barrier. These ages are lower bounds on time spent queued. In the first queue, the four leading writers had waited a median 59.3 ms, the revoker 17.8 ms and the four trailing requests a median 6.6 ms. The full revocation command took 77.6 ms including startup. In the separate interruption, the four writers had waited a median 8.4 ms when sampled. The final audit verified 168 frames and the test found 84 revision pairs.

The first rehearsal recorded the same outcomes before the per-key revision check was added. Its initial burst had a p95 of 72.7 ms. A later run alongside the other issuer tests again recorded 84 acceptances, 64 denials and zero failures. Across its 148 attempts, p50 was 89.7 ms and p95 was 167.9 ms. Machine load, the deliberate barriers and small samples affect the measurements. For four requests the p95 is the maximum. These observations establish no throughput or latency guarantee.
