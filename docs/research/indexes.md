# Authenticated document pages

> **Frozen at 0.3.0-dev.15.** This chapter describes that version and gets no more changes. For the current version read [Related lists and documents](../guide/pages/lists-and-documents.md).

Use `GET /projects/a/flows?limit=20` to discover the first twenty flow IDs and their individual revisions. Fetch a document when its revision differs from the one you have. The same optimization applies to `GET /projects` for the [independent document profile](documents.md). The response, grants, sort order and cursor are unchanged.

The [host](../../packages/http/web.hrl) asks PostgreSQL for the latest row of each candidate, then authenticates a short prefix of its encrypted frame. A page of 100 indexed documents plus one lookahead transfers 6,868 bytes of frame prefixes. The two keyed indexes, ordinals, revisions, lengths, project check, ID catalog and protocol overhead add to that figure. Actual disk reads depend on PostgreSQL storage and caching. See the [page measurements](evidence.md#document-pages-and-placement) and [reproduction script](../../bench/postgres/pages.sh).

## What a page verifies

1. The host checks the bearer, project grant and collection visibility before selecting IDs. It verifies the immutable project revision and opens the complete encrypted ID catalog under the existing shared catalog lock. A project list starts from authorized project keys instead.
2. The [document reader](../../packages/server/documents.hrl) takes at most `limit + 1` IDs after the cursor. The host derives their physical keys from the project, root collection and document ID. Only keyed indexes reach PostgreSQL. The latest revisions come from one cursor snapshot. A missing row named by the catalog, including the lookahead, fails the page.
3. The host checks the entity index against the expected physical key and authenticates each returned revision before exposing any item or cursor. The transaction rechecks the active directory before returning the result. A failed check gives the usual opaque denial.

Updating a document with unchanged membership and links still appends one frame. The proof lives in that frame. No separate revision table, additional write lock or project-wide revision is needed. The ID catalog changes at creation and deletion. Reverse references continue to use their separate encrypted source buckets. Ordinary collections and SQL projections still open complete frames.

## Storage format

The [codec](../../packages/server/seal.hrl) adds 40 bytes to eligible frames in a document namespace. The first 68 bytes contain the following fields in order.

| Bytes | Field |
| --- | --- |
| 8 | `AIVDOC01` format marker |
| 32 | HMAC-SHA-256 of the bound metadata, frame length, nonce and authentication tag |
| 12 | Random nonce for the encrypted command |
| 16 | Complete authentication tag for the encrypted command |

The existing storage key derivation uses a separate `document-revision-v1` label for the MAC. The authenticated context includes the namespace, storage shape, cipher, key identifier, position, request and entity indexes, revision and format marker. A distributed deployment also binds the primary. Including the marker in the command's authenticated data prevents stripping the prefix to select the old encoding. The format introduces no timestamp, plaintext document ID or searchable application field.

**A revision check does not verify the ciphertext body.** Damage confined to the body can leave the revision list readable. A document read, receipt replay, deep audit or key rotation verifies the complete frame it opens. Run `aivk audit PROJECT --postgres NAMESPACE --deep --json` to check all retained frames and revision continuity. The [storage limits](storage.md) still apply. A privileged operator can remove history or restore an older consistent snapshot. Audit does not rebuild the ID catalog or inbound links from business records.

## Upgrade an existing document service

- For an unchanged, single-primary 0.2.0-dev.27 document namespace, keep the same manifest, role, storage key and grant directory. Validate a backup and run a deep audit. Drain all old application hosts and stop old maintenance jobs before enabling new writes. Replace readers, writers, packaged services and maintenance tools together.
- The new host accepts **mixed history**. It authenticates and decodes each original frame in full, including a lookahead, before trusting its revision. If an old random nonce happens to start with `AIVDOC01`, the host fetches the exact original request and requires full authentication. Upgrading alone leaves history untouched. The first edit writes the new format for the edited document if it fits. An older host cannot read the new format. The existing contract does not fence out an old binary, so restarting one after those writes is unsafe.
- To convert eligible older rows, use the normal [storage key rotation](storage.md#changing-keys-and-algorithms) procedure on a tested backup first. Rotation authenticates every original command, reseals it and verifies the returned bytes. Recheck with deep audit before resuming service. A rollback to old software requires restoring a compatible snapshot and reconciling later writes.
- A command can still occupy all 1,048,576 bytes. Commands above 1,048,536 bytes use the original encoding even after rotation to stay within the existing 1,048,604-byte database limit. Pages containing these rows or unconverted history still transfer complete frames. Use smaller pages if this dominates the workload.

## Reproduce the checks

An [offline fixture](../../tools/cli/tests/fixtures/document_frames.escript) forces the old nonce to share the marker under both ciphers. The [PostgreSQL tests](../../tools/cli/tests/access_postgres/documents.rs) alter the marker, MAC, nonce, tag, frame length, request index, entity index and revision. They check a damaged lookahead, body-only corruption and an exact 1 MiB command. An optional upgrade test uses a trusted 0.2.0-dev.27 executable to create the original history, verifies a retry and one new write, then rotates the key and reopens the converted history.

```sh
cargo test --locked --offline --test seal_lookup
# Set AIV_TEST_DATABASE_URL to a disposable loopback PostgreSQL database.
cargo test --locked --test access_postgres document_pages_ -- --test-threads=1
# Optional. Use a complete, trusted installation of 0.2.0-dev.27.
AIV_TEST_LEGACY_KIT=/path/to/0.2.0-dev.27/bin/aivk \
  cargo test --locked --test access_postgres document_pages_read_a_real -- --ignored
# Run separately on an idle machine with Docker.
just pages-bench
```
