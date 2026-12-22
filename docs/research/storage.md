# Storage and audit

The standalone entity projection, protected contact reader and typed ledger have different boundaries. Use [identity and access](access.md) for role-filtered document transactions. The delivery worker has [its own credentials and limits](dispatch.md).

## Entity projections

The [entity example](../../examples/entities/infra/entities.aivl) decides which values PostgreSQL can see. This unreleased variant adds a contact address to the document. Keep `infra/entities.aivl` under separate review. An implementation agent must never gain SQL visibility by adding an index, widening a role or changing a function.

```aiv
entity Workspace
  id Id

entity User
  id Id(UUID)

entity Document
  id Id
  workspace WorkspaceId
  owner UserId
  title String(160) Exp
  content String Exp
  editor_note String
  contact_email String PII
  status Draft | Published Exp

storage
  index workspace
```

The commands below use the original example. To inspect the classification, run them with a Kit built from this branch against a copy of the project containing the extra field.

```sh
bin/aivk teach --entity --ids --columns
bin/aivk inspect examples/entities --json
bin/aivk generate examples/entities
```

The [compiler](../../tools/cli/src/infra/entities.rs) resolves references in two passes and emits `schema.sql`, `storage.json`, `entities.json` and `manifest.json` under `examples/entities/build/aiv_infra`. Inspect the per-field decisions before installing anything. The [adapter](../../packages/postgres/src/lib.rs) checks the schema on initialization. See [compiler cases](../../tools/cli/tests/entity_contract.rs) and [PostgreSQL cases](../../tools/cli/tests/entity_storage.rs).

- **Default.** The compiler omits unmarked data fields such as `editor_note` from SQL. This is the baseline protection.
- **PII.** Mark personally identifiable information directly on the field to require stronger protection. For `contact_email`, `inspect --json` and `entities.json` report `projection` as `omitted` and `classification` as `PII`. Only marked fields carry the classification. The projection neither stores nor encrypts omitted values. It keeps no history of reads.
- **Exp.** The projection includes the field in plaintext. Existing database grants and application checks still apply. The marker grants no reader or HTTP rights. Aiv cannot account for each direct SQL read. A [typed transaction](access.md) can separately project approved fields in its encrypted ledger. Its deep audit checks retained revisions and projections. It does not populate entity tables.
- Only a primary identity or a resolved entity reference gets automatic visibility. `external_id String` stays private. `owner UserId` must reference `User.id`, inherits its SQL type and never generates a user. An arbitrary request key in an encrypted ledger still uses a keyed index. Visible IDs reveal links between rows.
- The [spelling test](../../tools/cli/tests/visibility_tokens.rs) adds three markers to a fixed fragment. With o200k_base and cl100k_base the original costs 29 and 28 tokens. `Exp` gives 32 and 31. Both `Expose` and `Exps` give 35 and 34. Only `Exp` requests plaintext. This measures spelling alone. Comprehension and repair cost remain unmeasured.
- A projection cannot mix with other infrastructure plans or a second visibility list. An omitted field cannot be indexed. `visible status` and general `access` blocks fail with I007. Use the separate manifest-level access policy for a typed document service.

Use one final `PII` on a scalar field, including an enum. Combining it with `Exp` in either order, repeating it, marking an identity or reference, or indexing the field fails with `I007`. So does a stray bar such as `String | PII`, which would otherwise read as an enum and lose the classification. Existing uses of `PII` as an entity name or enum tag retain their meaning.

**Review before deployment.** For a classified plan the PostgreSQL adapter includes the marked fields and their types in the existing `aiv_contract` digest check. Adding, removing, moving, renaming or retyping a marked field can leave the SQL unchanged and still invalidate the installed contract. Review the change and plan a migration or use a fresh schema. No Kit command installs or migrates an entity projection yet. Only the Rust adapter does, and it refuses the changed contract. Plans without classified fields retain the previous digest format. This check detects drift. Anyone who controls the plan producer or the database remains inside the trust boundary.

**Service boundary.** The marker requires no separate permissions block and implies no role, consent or authorization. A [separate service contract](roadmap.md#protect-confidential-fields-and-audit-access) must cover encryption, verifiable consent for the specific operation and a durable access history. Deny the operation by default when those guarantees are missing.

### Identity and storage types

| Declaration | PostgreSQL 19 representation | Choice |
|---|---|---|
| `id Id` | UUID with uuidv7() default | Time-ordered, reveals approximate generation time |
| `id Id(UUID)` | UUID with uuidv4() default | Random, avoids the v7 timestamp |
| `id Id(Incremental)` | BIGINT generated always as identity | Compact, enumerable, gaps allowed |
| `String` | TEXT | No implicit 255-character rule |
| `String(n)` | TEXT with char_length check | Limit on characters, including trailing spaces |
| `Int16`, `Int32`, `Int64` | SMALLINT, INTEGER, BIGINT | Signed 2, 4 and 8 byte fields |
| `Bool`, `Bytes` | BOOLEAN, BYTEA | Logical and binary data |
| Tags such as `Draft` and `Published` | TEXT with C collation and a membership check | Exact case-sensitive tags |

Use [native UUID generation](https://www.postgresql.org/docs/19/functions-uuid.html). Both UUID modes check the version, including null extraction for invalid variants. IDs are identifiers, never proof of authority. The types above refine the SQL projection only. They make no promise about BEAM memory layout. In UTF-8, the limit counts code points, so one visible grapheme can use several positions. The checked TEXT choice avoids the [trailing space exception in varchar(n)](https://www.postgresql.org/docs/19/datatype-character.html). See [numeric ranges](https://www.postgresql.org/docs/19/datatype-numeric.html). The compiler restricts secondary indexes to references, integers, Boolean, tags and bounded strings of at most 512 characters on a standard 8 KiB PostgreSQL installation. Names ending in generated relation suffixes are reserved.

One [rollback-only trial](../../bench/postgres/types.sql) inserted 100,000 keys into each fresh table with its primary index already installed. [Recorded sizes](../../bench/postgres/types.json) include page overhead for the index. The ordered 26-digit ASCII values are synthetic. They test representation, without invoking a ULID generator.

| Key | Bytes per value | Primary index bytes |
|---|---:|---:|
| BIGINT identity | 8 | 2,260,992 |
| UUIDv7 | 16 | 3,178,496 |
| UUIDv4 | 16 | 4,268,032 |
| 26 characters, TEXT | 27 | 4,997,120 |
| 26 characters, VARCHAR(255) | 27 | 4,997,120 |

Both text tables occupied 6,029,312 heap bytes. Random inserts can change index occupancy. Neither execution time nor model quality follows from these sizes.

## Owner-only email replies

The [offline privacy example](Aiv-tour.html#tour-privacy) checks an edition 4 copy, an explicit denial and three invalid replacements.

The protected email profile has **one purpose**. An authenticated person may ask for their own stored email. The [Aiv rule](../../examples/privacy/src/main.aivl) can narrow that right by returning `privacy.deny()`. It cannot grant access to another person's value.

```aiv
main viewer:privacy.Principal email:privacy.Email = privacy.reply(viewer,email)
```

```diagram
Trusted operator | Provision a versioned email under its owner in a dedicated encrypted history
Private pipe | Accept a bearer credential and requested owner, never an address or asserted viewer
Identity check | Resolve the digest and match the requested owner before any record lookup
Restricted reader | Authenticate and decrypt the current email for this owner
Aiv rule | Receive opaque Principal and Email values and propose one Reply
Release check | Match the original recipient and address, reread the revision, recheck the credential
Private response | Return the authorized address or one uniform denial
```

The [opaque types](../../packages/core/privacy.gleam) provide no unwrapping function. Importing `aiv/privacy` activates a [whole-project check](../../tools/cli/src/privacy.rs). The entry must have the nominal signature above. All functions must be pure, including unused helpers. Printing, tracing, writing, aborting, converting the email to JSON or returning an arbitrary string fails at compile time. This also rejects harmless logs. Ordinary strings in other programs have no confidentiality label. Inspect [negative examples](../../tools/cli/tests/privacy.rs).

The [reader](../../runtime/beam/privacy.erl) authenticates **every request**. It limits the voting process to one second and a maximum heap setting of 262,144 words. It verifies the bound reply against the original request, then reloads the record and credential. A change to the revision or address, revocation, timeout, malformed request or denial produces `{"error":"denied"}`. Only a successful reply contains `{"email":"a@example.invalid"}`. Timing is observable. The final checks and pipe write are separate operations. Revocation cannot retract data already delivered.

### Reproduce a protected read

Use a fresh local PostgreSQL 19 instance with separate admin and reader connections as in the [setup guide](../../README.md#run-a-postgresql-service). Create the dedicated `aiv_contact_reader` login. Supply a separate random `AIV_CONTACT_SECRET` following the [manifest](../../examples/privacy/aiv.toml). The name lives in the manifest, the value stays outside PostgreSQL. Do not mix the contact namespace with another service.

```sh
just kit
bin/aivk teach --privacy --provision
bin/aivk discover main.main examples/privacy --all
bin/aivk deploy examples/privacy --postgres contacts --dry-run
# Inject the deployment URL and contact key.
bin/aivk deploy examples/privacy --postgres contacts
bin/aivk provision examples/privacy --postgres contacts
```

Pipe exactly one line such as `{"id":"r1","key":"alice","version":0,"value":{"email":"a@example.invalid"}}` followed by EOF into `provision`. The [operator path](../../packages/server/contact_store.hrl) accepts an expected revision, writes a sealed frame and returns only a receipt. It never evaluates the Aiv rule. Retry the identical request after an uncertain commit. Use a new request ID with the last acknowledged version for a change.

Use a separate process with only the service URL, contact key and `AIV_IDENTITY_FILE`. Set the latter to an absolute path to a regular, single-link Unix file owned by the service user, mode 0600, at most 1 MiB. Keep every parent directory under trusted control. Use separate files and credentials per service. The digest map has no namespace field. Replace it atomically to revoke entries.

- Generate 32 random bytes per credential and encode them as 64 lowercase hexadecimal characters. Store `{"tokens":{"<digest>":"alice"}}` where the digest is lowercase hexadecimal SHA-256 of those 64 ASCII characters. Never put the original credential, a password or an email into this file.
- Run `bin/aivk audit examples/privacy --postgres contacts --deep --json` and then `bin/aivk run examples/privacy --postgres contacts`. Use a trusted local pipe with one JSON object per line, such as `{"token":"<credential>","owner":"alice"}`. The pipe adapter must bound each line to 4,096 bytes including the delimiter before buffering. Keep both streams out of logs. Never pass credentials as command arguments.
- The reader receives SELECT on the contract and ledger, with no INSERT grant or append policy. The database enforces service isolation. The trusted host enforces person-level authorization. A compromised host with the key and service login could read the namespace. There is no HTTP transport for this entry, token issuer, built-in expiry, general-purpose information flow proof or automatic protection of other services. See [authorization guidance](https://cheatsheetseries.owasp.org/cheatsheets/Authorization_Cheat_Sheet.html) and [session management](https://cheatsheetseries.owasp.org/cheatsheets/Session_Management_Cheat_Sheet.html).

The [integration tests](../../tools/cli/tests/privacy_postgres.rs) cover two people on a shared pipe, 20 rejected inputs between valid requests, live revocation between requests, explicit refusal, direct SQL write denial, unexpected grant detection, encrypted history and replay after an update. A separate test rotates from AES-GCM to ChaCha20-Poly1305, checks the old key fails, replays a receipt and verifies the owner can still read the email. These tests use generated credentials in an isolated database.

### Protected read measurements

Run `just postgres-privacy-bench` on the same disposable setup as the [other PostgreSQL trials](../../bench/README.md). Each round used a new process and a two-person identity file. Within a round a single client alternated a valid self request and a second valid token asking for the same owner's address. We warmed up with 32 pairs, then checked every reply and stderr across 512 measured pairs. The [observations](../../bench/postgres/dev14.json) include 1,536 validated self reads and 1,536 validated denials over a local pipe.

| Round | Self p50 / p95 in ms | Denied p50 / p95 in ms |
|---|---:|---:|
| 1, concurrent workspace tests | 2.282 / 10.620 | 0.735 / 4.449 |
| 2 | 1.969 / 2.886 | 0.624 / 0.939 |
| 3 | 2.116 / 2.714 | 0.699 / 0.913 |

The self path checks the file and reads the encrypted record twice. Cross-owner requests stop before PostgreSQL. Uniform error bodies do not make those paths indistinguishable by time. No HTTP, multi-client capacity or large-directory claim follows. Measure lookup cost with realistic identity providers and revocation latency before optimizing.

The same evidence file includes one repeat of the ordinary transaction HTTP and migration tests while other checks ran. The 1,024-row cipher change took 1,728 ms and verified 1,024 receipts. Deep audit took 1,384 ms. The HTTP and pipe workloads use different transports, operations and authorization. Their timing difference cannot isolate the cost of confidentiality.


## Where encryption runs

The compiler owns the approved cipher and key reference. The [Aiv runtime](../../packages/server/seal.hrl) owns key separation, the authenticated frame layout and validation. A project does not import a cryptography package or choose its own key handling. [OTP crypto](https://www.erlang.org/doc/apps/crypto/crypto_app.html) calls the native provider, OpenSSL on the test machine. This preserves a maintained implementation of standardized primitives. [OWASP's storage guidance](https://cheatsheetseries.owasp.org/cheatsheets/Cryptographic_Storage_Cheat_Sheet.html) discusses authenticated modes and the risks of custom algorithms.

```sh
bin/aivk inspect examples/booking --crypto
bin/aivk teach --crypto
```

The [local probe](../../runtime/beam/crypto_check.escript) uses the selected algorithm, a disposable random key and a synthetic record. It reports the local provider, OTP version, round trip and rejection of a changed tag, changed revision and wrong scope. P423 withholds confirmation if a check fails. The [test](../../tools/cli/tests/seal_lookup.rs) runs both ciphers with unusable deployment inputs. The command never loads a deployment key, opens a database or executes an application. Use `audit --deep` separately for a real deployment. This probe cannot establish provider certification, key custody or the identity of a running service.

### Measuring encryption changes

The [recorded samples](../../bench/postgres/dev20.json) cover two isolated experiments and four series of real HTTP requests on this development machine. These experiments changed neither the stored frame format nor the released encryption path.

1. `just postgres-prepared-bench` compares the current API with [prepared OTP handles](https://www.erlang.org/doc/apps/crypto/crypto.html#crypto_one_time_aead/4). Prepared calls append the tag to the ciphertext. Converting to the existing order costs work. At 1 KiB the paired median change in seal and open time was −4.3% and −1.4% with AES, and −3.8% and −2.7% with ChaCha. At 512 KiB opening took 1.9% and 1.7% longer respectively. Both readers opened both writers' frames and rejected all 192 negative checks in this run.
2. `just postgres-lookup-bench` stages a [request-scoped index experiment](../../bench/postgres/reuse.patch) in a temporary directory. For a 63-byte synthetic AES request the medians of eight round means changed from 7.54 to 3.85 microseconds for the local write work and from 5.27 to 4.11 for a read. These include index derivation, with a fresh nonce on each write. They exclude SQL, transport, authorization and durability.

The [HTTP test](../../tools/cli/tests/native_host.rs) used AES-256-GCM and a fresh namespace per run. Each run checked 32 warmups and 512 requests per cell for three operations at one and eight clients. All 28 runs checked 1,056 stored commits each. The 86,016 timed requests exclude warmups. Each series compared the unchanged implementation to the indicated variant, with balanced order, on its own disposable loopback PostgreSQL 19.0 cluster. Values are changes in arithmetic mean requests per second relative to the control in the same series.

| Variant | Runs | Commit 1 / 8 | Replay 1 / 8 | Read 1 / 8 |
|---|---:|---:|---:|---:|
| Reuse indexes | 4 | −14.0% / +3.0% | +9.7% / −0.8% | +6.5% / +3.2% |
| Reuse indexes, repeat | 8 | −13.4% / +0.1% | +0.4% / −1.6% | +3.2% / −8.9% |
| Reuse and combine lookups | 8 | +3.1% / +2.6% | −5.6% / −3.1% | −9.0% / −3.2% |
| Combine lookups only | 8 | −1.6% / +8.5% | −8.6% / −4.8% | −5.3% / −2.2% |

The [query variant](../../bench/postgres/query.patch) selects a receipt or the latest revision in one statement after acquiring both transaction locks. With eight clients all four paired commit rates improved and mean p95 fell from 7,782 to 7,460 microseconds. All four replay rates fell. Even the unchanged standalone read path fluctuated by several percent. The data do not establish the cause of these movements or a general end-to-end gain. Keep the existing implementation and repeat on a controlled host with a preselected workload and tail latency budget. The [reproduction notes](../../bench/postgres/dev20.md) retain each treatment separately.

## Storage contract and key custody

Every durable transaction entry, including the raw compatibility entry, requires a [manifest](../../examples/booking/aiv.toml). The vote, types and request remain unchanged. The key stays outside the source tree. No encryption setting is needed for a program that never persists data.

```toml
[encryption]
cipher = "aes-256-gcm"
key_id = "v1"
key_env = "AIV_SECRET"

[postgres]
role = "aiv_booking"
```

The [compiler](../../tools/cli/src/database.rs) rejects missing settings, unsupported algorithms, inline key properties and invalid names. Both `aes-256-gcm` and `chacha20-poly1305` require a random 32-byte root key encoded as 64 hex digits. Generate it once for a given key version. Never use a password, commit the value or provide it in a prompt. Keep a recoverable copy outside the database. A syntactically valid string alone does not establish randomness. Missing or incorrect keys stop the service. Compilation, inspection and dry runs need no secret.

The [host](../../packages/server/seal.hrl) uses [OTP authenticated encryption](https://www.erlang.org/doc/apps/crypto/crypto.html) on the original request before SQL. A fresh 12-byte nonce and a 16-byte authentication tag accompany the ciphertext. The scope, shape, algorithm, key version, position, two indexes and revision are authenticated. Separate labels derive the frame key, lookup key and stored confirmation from the random root using [HKDF-Expand](https://www.rfc-editor.org/rfc/rfc5869#section-2.3). The confirmation lets a service reject an incorrect key even for an empty history. It cannot decrypt a record. Never reuse root keys across deployments.

[Authenticated document pages](indexes.md) use a separate derivation label for revision proofs. Reading a value, auditing history and rotating keys still require complete frame verification.

| Location | Available information |
|---|---|
| Agent and repository | Approved algorithm, non-secret key label, variable name, login and domain types |
| Trusted host | Root key during setup, derived keys, request and decoded state |
| PostgreSQL | Namespace, role, shape identifier, algorithm, key label, confirmation, two keyed equality indexes, revision, size, ciphertext, access patterns and fields explicitly disclosed by the access policy |
| Outcome trace | Operation outcome, HTTP status and duration, without record values, ids or keys |

The Kit starts [BEAM subprocesses](../../packages/postgres/src/lib.rs) with a small environment. The compiler and packager receive no storage credentials. Key confirmation receives the active key. Verification receives the active key and service URL. Rotation needs both keys and the deployment URL. The service drops its key and URL from the BEAM environment after opening storage. The entry runs in that process, so the packager [checks its compiled modules](outbound.md#keep-the-program-away-from-the-credentials) and stops with N105 if one could read a file, start a program or reach another process. These measures reduce inheritance. They cannot guarantee erasure from memory, prevent access by a privileged OS user or protect a compromised authorized service. Direct escript launches inherit the caller's environment. Supply only the required inputs.

**Database transport.** The embedded client reads `AIV_PG_CA_FILE` when configuring each PostgreSQL pool. Use a protected, absolute path to the deployment CA bundle. This is separate from the encryption key. The [connection guide](transport.md#connect-to-a-postgresql-host) explains server identity verification, reconnects and how to keep the local preview. The legacy native read adapter remains loopback-only.

**Production direction.** Private environment injection is a local integration. [OWASP describes process inheritance, dump and logging risks](https://cheatsheetseries.owasp.org/cheatsheets/Secrets_Management_Cheat_Sheet.html). Prefer workload identity with an external key management service. With [envelope encryption](https://docs.cloud.google.com/kms/docs/envelope-encryption), only a wrapped data key could live beside the ciphertext. Rewrapping could change the master key without rewriting the payload. A compromised data key or a changed data cipher still requires a full rewrite. KMS support, automatic lifetime limits, client certificates and independent history checkpoints remain open. No production security certification is implied.

**Legacy SQL visibility.** Projects using `storage.toml` still use a manifest list instead of the entity form above. The separate [read adapter](../../packages/postgres/src/lib.rs) can only use intentionally visible SQL projections. Each column must be named once under `[encryption.visible]`, for example `books = "id title"`. New fields, missing entries and wildcards fail compilation and bundle loading. See the [example](../../examples/notebook/aiv.toml) and [boundary tests](../../tools/cli/tests/storage_policy.rs). Projection columns are plaintext. They are outside the managed ledger audit and migration. Keep private records in a transaction history. The file journal also encrypts records and rejects old formats. There is no file conversion tool.

## Generated PostgreSQL policies and audit

For a ledger, `storage.visible` describes metadata. `storage.sql_plaintext` in `inspect --json` and `audit --json` names the fields intentionally disclosed to SQL, including an empty list when there are none. A catalog check reports the contract. Add `--deep` to compare each stored projection with its authenticated frame. Guarded writes seal the complete command and the opaque writer reference together. The original client cannot supply that internal reference. See [the document boundary](access.md) for replay and transfer semantics.

```diagram
Approved manifest | Fix the login, cipher, key version and checked record layout
Deployment owner | Review generated SQL and install one schema per namespace
Restricted login | Read the binding and ledger, append only in ordinary transaction services
PostgreSQL | Enforce row security, table privileges, sizes, keys and unique revisions
Live audit | Compare the installed catalog to the approved plan
Deep audit | Authenticate each retained frame and check revision continuity
```

Follow the [setup guide](../../README.md#run-a-postgresql-service) to provision a dedicated login in a fresh local PostgreSQL 19 database. Use separate owner and service URLs. Never start the service with administrator credentials.

```sh
bin/aivk inspect examples/booking --json
bin/aivk deploy examples/booking --postgres reservations --dry-run
bin/aivk deploy examples/booking --postgres reservations
unset AIV_ADMIN_DATABASE_URL
bin/aivk audit examples/booking --postgres reservations --deep --json
bin/aivk serve examples/booking --postgres reservations --port 9186
```

For guarded entries, the contract also carries the [active directory epoch and digest](access.md#activate-a-directory). Key rotation leaves both intact. The [generator](../../packages/postgres/src/policy.rs) creates `aiv_tx_reservations`, removes public schema and table grants, enables and forces [row security](https://www.postgresql.org/docs/19/ddl-rowsecurity.html) and binds policies to the service login and session identity. Both modes grant schema usage and reads on the contract and ledger. Only a transaction service receives INSERT on the ledger. A protected reader cannot append. The service has no UPDATE, DELETE, TRUNCATE or schema creation authority. The deployment owner retains maintenance rights. Deploying a matching plan again checks the existing installation. Drift stops deployment without a silent repair. Login creation, password issuance and retirement remain separate.

[Catalog checks](../../packages/postgres/src/policy/catalog.rs) compare roles, memberships, owners, grants, tables, columns, constraints, indexes, policies and predicates. Unexpected triggers, rules or functions in the managed schema fail the audit. The check rejects access to other application tables, excessive role rights and callable user-defined definer routines. `audit` is read-only and exits unsuccessfully on findings. `--json` emits success on stdout or a diagnostic on stderr. `--deep` also scans the retained history using a read-only repeatable snapshot and reports its row count. The check does not replay business rules. Full catalog checks run at deployment, startup, migration and explicit audit. Already open pools do not continuously monitor policy changes.

Isolation is per service namespace. Ordinary services rely on trusted clients. The access profile adds local end-user authorization in the host. A stolen transaction login can append invalid opaque rows and disrupt availability. A superuser can bypass row policies. A privileged administrator can delete a final revision or a whole stream, or restore a consistent older backup. Detecting all such omissions requires independently protected evidence. A valid audit describes the observed snapshot only.

## Persistence and failure

```diagram
Trusted local client | Submit stable id, key, expected version and exact proposal
Aiv connection pool | Bind a write to the installed contract on one of four connections
Transaction locks | Lock the request id and then the record key using opaque indexes
Existing receipt | Replay an identical request or refuse conflicting reuse
Current state | Authenticate and decode prior state, check the proposed revision
Aiv vote | Commit the exact proposal or reject it without a write
Durable acknowledgement | Return the receipt only after PostgreSQL commits
```

The [Aiv pool](../../packages/server/postgres.hrl) lends a connection for the entire transaction. The [embedded client](../../packages/postgres/query.hrl) sends generated statements and typed binary values separately. If a transaction fails or its caller exits, the pool discards the connection. The client never retries a write automatically.

[Transaction-level locks](https://www.postgresql.org/docs/19/explicit-locking.html) coordinate processes. Collisions can delay unrelated work. The runtime verifies decoded identities after lookup. Rejected requests do not reserve an id. After an ambiguous disconnect retry the same envelope with the same id. The receipt and revision derive from the same immutable proposal.

In an ordinary service a standalone read checks the login, session settings and key binding and obtains the latest frame in a single SELECT, using one snapshot. Version zero requires a matching contract and an absent record. Writes hold a shared contract lock through commit. A stale service rejects new requests after rotation, including lookups of unknown keys. A read already in flight can finish from its earlier snapshot. The binding enforces wire compatibility and key identity. Changed business intent can remain undetected.

With `AIV_TRACE=1` the [host](../../packages/server/ledger.hrl) emits one post-transaction outcome on stderr. The [host suite](../../tools/cli/tests/native_host.rs) runs two packaged processes, 48 identical requests, 12 contenders, a stuck vote, rollbacks, an unavailable database and real process termination on both sides of persistence. A deferred constraint trigger forced COMMIT to fail after INSERT. The service returned 503, another connection found no row and retry committed once. This covers single-record writes on loopback. A process kill does not model power loss or loss of the server.

## Changing keys and algorithms

A manifest edit alone cannot rewrite an installed database. The Kit fails closed on a mismatch. An explicit deployment step performs the entire conversion of one managed namespace. Use an offline maintenance window.

1. Back up the database, manifest and independently held key. Rehearse a restore. Check disk and WAL capacity. Stop writers and drain reads. Run `audit --deep` with the old settings.
2. Keep the old manifest as `previous.toml`. Select a fresh `key_id`, a new `key_env` and optionally a different supported cipher in the new manifest. Keep the entry, shape and login unchanged. Supply both keys to the migration process. Never reuse a retired key version.
3. With the owner URL, run `bin/aivk migrate examples/booking --postgres reservations --from previous.toml`. The command acquires exclusive locks, validates the old binding and checks each revision in cursor batches of 16. It rebuilds both indexes, authenticates the returned record against the original bytes and replaces the contract. One transaction covers all records and the contract. The CLI reports a verified count.
4. Switch to the service URL and new key alone. Run `bin/aivk audit examples/booking --postgres reservations --deep --json`, check counts and replay a known receipt before restarting. Protect old keys while retained backups require them. [Key rotation and data re-encryption](https://docs.cloud.google.com/kms/docs/key-rotation) are separate operations.

A failure before commit rolls back the rewrite. If the connection drops during COMMIT, audit both manifests with their matching keys to determine the installed state before retrying. A post-commit catalog error requires inspection. An interrupted migration restarts from the beginning. No online switch, automatic rollback after commit, compaction, arbitrary SQL conversion or cross-namespace atomicity is promised. One update per frame and a long exclusive lock limit large installations. A future online variant needs a second versioned history, a bounded catch-up pass, an audited cutover and a recovery plan.

**Restore rehearsal.** The [backup trial](../../bench/postgres/restore.sh) streamed a real PostgreSQL 19 logical dump into a second database of the same disposable cluster. An audit without a key failed with P403. A different valid key failed with P404. The original key recovered the original response and receipt, and a second audit confirmed a single row after retry. This check covers a logical restore where the service login already exists. It does not test cluster failover or recovery of an external key store. Run `just postgres-restore` with Docker, Bash, openssl and jq.

**Trusted dev.12 import.** Retire all old processes and credentials first. Run `bin/aivk migrate examples/booking --postgres reservations --import-v1` against the original database with the new manifest, key and owner URL. The [import test](../../tools/cli/tests/history_import.rs) checks refusal on corruption, untouched neighboring data, two imported revisions and replay of the original receipt. Legacy CRC checks consistency only. The import removes legacy rows for the selected namespace and leaves a retired shape marker. Old pages, WAL and backups may retain plaintext. Protect and expire those copies separately.
