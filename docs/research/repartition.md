# Move a project to independent documents

Use `aivk repartition` to split an existing [related aggregate](related.md) into [independent documents](documents.md) on the same PostgreSQL primary. Keep the original encrypted ledger. **A verified return to that ledger is possible until the first new ledger write on the destination, including project creation.** Even an edit followed by an undo creates receipts and closes this rollback path.

This is an offline operation over **every project in the namespace**. It needs a maintenance window, one deployment operator, both application snapshots and both keys. The command leaves both services disabled. A PostgreSQL check constraint on the retired service requires its grant digest to stay empty. Even an operator with the current epoch cannot activate that directory through `grants`. The deployment owner can change the database schema. Restrict that login and never remove the constraint by hand.

## Prepare the change

- Start with a nonempty, guarded, single-primary service. Use per-project grants. Private allocation, sharding, external dependencies and combining this change with a different record, reference, limit or field or collection permission are unsupported. Each manifest must name a different restricted database login. The ciphers and key references can differ.
- Compare `bin/aivk inspect examples/narrative --web` and `bin/aivk inspect examples/documents --web`. Review the new vote, ownership fields, routes and reader permissions. Project-wide named queries and cross-document batches require application changes.
- Back up both project trees, the database, keys and private grant directories. Keep the exact Kit and both project snapshots for rollback. Rehearse on a disposable restore. Preserve the aggregate key and history for the lifetime of its receipts.
- Provision the document service login and prepare a fresh namespace name. The migration creates the namespace itself. Stage a [private directory](access.md#activate-a-directory) with the target namespace and policy digest. Never reuse a directory across the two services.
- Resolve uncertain requests against the original service. Drain writers, readers, dispatchers and retries before disabling grants. Keep the original directory available separately. Stop queued grant changes and key rotations.

The following example assumes the aggregate is active at epoch 1 in `stories`. Use the actual epochs from your audits. Operator commands need `AIV_ADMIN_DATABASE_URL` and the configured keys. For the sample applications the split requires both `AIV_NARRATIVE_KEY` and `AIV_DOCUMENTS_KEY`. Run each service audit in its own environment with that login's `AIV_DATABASE_URL` and key. Keep deployment credentials out of services.

## Split and verify

```sh
# Aggregate service account, before draining
bin/aivk audit examples/narrative --postgres stories --active --deep --json

# Deployment account, after draining
bin/aivk grants examples/narrative --postgres stories --expect 1 --disable
bin/aivk repartition examples/narrative examples/documents \
  --postgres stories --into stories_docs --expect 2
```

The [administrative program](../../tools/cli/src/repartition.rs) compiles both checked applications into an isolated temporary worker. [One database transaction](../../packages/server/repartition.hrl) locks both namespace names and the source tables, checks the live policy, key binding and disabled epoch, and creates the target with grants disabled. It authenticates every original revision in order, validates IDs, limits and references, and calls the supplied aggregate vote with its previous state. A historical decision rejected by that application snapshot aborts the split.

For each latest value the worker validates the metadata vote and each document's creation vote. It preserves the relative order of child rows inside their document. Cross-document list order remains available in the original history. It checks every child owner, local link and external target, then builds sorted active IDs and reverse links grouped by source root. It opens each saved frame again, compares the full command, reconciles row counts and checks both live policies and grant bindings before commit. No plaintext export or intermediate data file is created.

Success advances the disabled aggregate epoch to 3 in this example. Its audit now reports `"split_fenced": true`. The fresh target starts disabled at 0 without that restriction. Check the returned `projects`, `document_count` and `links` against your inventory. The two `rows` counts measure different things. The aggregate contains the entire revision history. The target starts each metadata, document, catalog and inbound bucket at revision 1. Empty catalogs and buckets need no row.

```sh
# Use the corresponding service account for each command
bin/aivk audit examples/narrative --postgres stories --deep --json
bin/aivk audit examples/documents --postgres stories_docs --deep --json

# Deployment account with AIV_IDENTITY_FILE set to the new directory
bin/aivk grants examples/documents --postgres stories_docs --expect 0

# Document service account with the same staged directory
bin/aivk audit examples/documents --postgres stories_docs --active --deep --json
```

Keep writers and retries stopped while checking reads and link visibility. Verify the new HTTP paths and version boundaries before accepting writes. A project ID can have many independent revision 1 documents. Clients must discard old version caches, reload each document and start a fresh request-ID space.

**Receipt retention.** Superseded values, actors, patch commitments and request IDs remain byte-for-byte in the source ledger. The split creates a synthetic writer for each project bound to the source history, both application snapshots, namespaces and source epoch. Old receipts cannot replay through a document endpoint. Never forward a pending aggregate request as a new document request. After a successful rollback the original actor can retry the original intent under current grants.

## Return before accepting writes

Stop document traffic. If the example directory was activated at epoch 1, disable it first. If you never activated it, omit the disable step and use `--expect-documents 0`.

```sh
# Deployment account
bin/aivk grants examples/documents --postgres stories_docs --expect 1 --disable
bin/aivk repartition examples/narrative examples/documents \
  --postgres stories --into stories_docs --expect 3 \
  --rollback --expect-documents 2
```

Rollback locks both ledgers and derives the entire expected copy again. A new, changed or missing row, a new document receipt, changed source epoch, failed vote or broken binding blocks the operation. Success advances both disabled epochs to reject queued activations and moves the check constraint to the document service in the same commit. It leaves all encrypted rows intact. In this example the aggregate is now at epoch 4 and the document service at 3. Confirm both with the service audits above. Only the document service should report `"split_fenced": true`. Resume the aggregate.

```sh
# Deployment account with AIV_IDENTITY_FILE set to the original directory
bin/aivk grants examples/narrative --postgres stories --expect 4
# Aggregate service account
bin/aivk audit examples/narrative --postgres stories --active --deep --json
```

A lost reply requires fresh audits of both namespaces before another attempt. The split refuses an existing target. If the target has accepted writes, preserve both ledgers and investigate under the document contract. Returning those edits to an aggregate needs a separate reviewed reconciliation. Independent documents can reuse child IDs, exceed aggregate size limits and carry incompatible revision and receipt histories.

## Verification

The [three final cutover trials](evidence.md#interrupted-migration-and-return) report the median times for interruption, retry and rollback.

The [PostgreSQL tests](../../tools/cli/tests/access_postgres/repartition.rs) exercise two projects, distinct logins and keys, private notes, reverse links, a cross-flow edge, prior receipts, stale epochs, both votes, corrupted superseded frames and refusal after an edit and undo. They check that PostgreSQL rejects activation even with the current epoch and that audit rejects a lookalike constraint. Run the ordinary tests with a disposable PostgreSQL 19 database in `AIV_TEST_DATABASE_URL`. The timed test uses its own Docker instance, interrupts the backend during target verification and retries on the same namespace.

```sh
. packages/postgres/env
cargo test --locked --offline --test access_postgres repartition::
just cutover-bench
```

One local run with the database constraint enabled exercised two projects with five source revisions. The last two aggregate requests totaled 735,802 bytes. The monitor observed a target readback query and terminated the migration session. The interrupted attempt returned after 3,543 ms. No target schema remained. The source epoch and encrypted history were unchanged. Retrying with the same name and epoch split 256 documents and 256 external references into 458 rows in 4,086 ms. Verified rollback took 2,692 ms. Both histories matched their pre-rollback bytes. These are individual CLI wall times including compilation while other tests ran on separate disposable clusters. Measure your own maintenance window on a restore.
