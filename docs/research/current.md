# Aiv today

**0.2.0-dev.14 · Edition 3 · 19 December 2026**

Aiv is an experimental language for software written by an agent from product requirements. The goal is to deliver correct changes at lower total cost while preserving explicit authority. A checked signature defines a PostgreSQL service. The storage contract requires encryption, generates database policies and lets the Kit audit and migrate a live history. A model can ask for usable functions without reading the whole application. An entity contract controls SQL visibility. A separate protected entry can release a stored email to its authenticated owner through a private pipe. The earlier product book is preserved as a dated research archive. Its setup instructions, source counts and service comparisons are retired.

## Start here

1. Read the [human setup guide](../../README.md). Run `just build`, then `bin/aivk run examples/approval`. Aiv has its own compiler in this repository. It uses a Rust implementation and emits BEAM executables through Erlang/OTP.
2. Keep the approved domain, manifest, allowed effects and acceptance cases outside the implementation assignment. An agent who can rewrite its evaluator or widen the manifest can defeat that process.
3. Read one checked operation with `aivk describe`. Ask for calls with `aivk discover`. Use `aivk teach` only for missing syntax. Apply a scoped body with `aivk fill`. Check the resulting behavior against a separate expectation.
4. For a service, install the locked driver with `just driver` and source `runtime/postgres/env` in the repository root. Provision a restricted login, supply the key privately, deploy as the owner and audit as the service. See [the executable example](../../examples/booking/src/reserve.aivl).

```diagram
Product owner | Defines outcomes, authority, state and acceptance cases
Aiv agent | Edits a bounded operation using checked call signatures
Aiv compiler | Checks syntax, imports, nominal types, transitive effects and record layout
BEAM service | Decodes a proposed write and calls a pure Aiv operation
Storage adapter | Encrypts the original frame and derives separate request and record indexes
PostgreSQL | Enforces generated permissions, row policies and revision uniqueness
Separate observer | Compares responses, final state and receipts after restart
```

## What the agent writes

The last expression determines the return type. A function ending in a print returns Nil. Named arguments can be inferred from approved `[inputs]` or annotated in a header. A typed transaction uses one public record type for the proposal and any existing state.

```aiv
main key:String next:domain.Reservation prior:Result(domain.Reservation,Nil) =
  let allowed = case prior
    Error(Nil) -> next.stage == domain.Held
    Ok(old) -> old.stage == domain.Held && old.items == next.items && next.stage != domain.Held
  key == "" || next.items == [] || !valid(next.items) -> tx.Reject("bad_items")
  !allowed -> tx.Reject("bad_transition")
  _ -> tx.Commit
```

[Domain definitions](../../examples/booking/src/domain.aivl) supply the record and enum names. The [schema pass](../../src/typed_vote.rs) accepts public closed records, fieldless enums, lists, String, Int, Bool and nullable fields represented by Result(T, Nil). It rejects opaque, recursive, overly large, open or ambiguous layouts. Missing keys, extra keys, unknown tags and wrong numeric kinds fail before the business function runs. A nullable key must still be present. Unknown or invalid records yield `invalid_record`. A mismatched nominal prior produces D004 at compilation even if both types have identical fields. [Executable checks](../../tests/typed_records.rs) cover the boundary.

No application SQL, JSON field traversal or exception handling is required for this entry. The runtime can persist only the original proposal. This narrows the risk of modifying state accidentally. A malicious or mistaken voter can still accept an invalid business proposal. A record definition cannot infer who may propose it.

## Discover calls by type

```sh
bin/aivk discover reserve.main examples/booking --from next.items --to Bool
bin/aivk discover main.route bench/discovery/project --args crate --to Int
bin/aivk discover main.assess bench/absence/project --args Int --to Int
bin/aivk teach --discover
```

The first query returns `valid(List(domain.Item))->Bool`. The next returns five authorized measurements. The last prints `none`. A miss means there is no compatible direct call in this checked scope. It says nothing about dependencies that have not been approved. A typo in the selector returns D003. Use `--args` for all inputs in order, `--from` for any position, `--name` for one spelling, `--all` for the full authorized inventory and `--json` for a machine response.

[Discovery](../../src/discover.rs) matches nominal identities, shared type variables, qualified imports, the caller's effect ceiling, call allowlists and possible import cycles. Its [type matcher](../../src/discover/typed.rs) cannot specialize a caller's unconstrained generic. Private functions in another module, generated trace sites and functions requiring callbacks stay hidden. The operation must already check. The tool does not invent an implementation, repair a broken project or prove that a dimension is a girth. Replacing girth with span passes the type checker and fails 388 behavioral cases.

## One letter per sigil

```aiv
main!Print,Trace = ~p(render(~t(validate(0))))

validate count =
  count < 1 -> ~e"empty"
  _ -> Ok(count)
```

The excerpt uses [render](../../examples/sigils/src/main.aivl). `~p"Hello $name!"` prints an interpolated String. `~p(expr)` takes a String. Both need Print. `~t(expr)` needs Trace, evaluates once and preserves the exact type and value. `~e"empty"` constructs Error with a literal code. `~e(reason)` preserves the error payload type. It never writes a log or aborts the process. Long names are rejected with P005 and a precise replacement. String contents remain untouched. Existing source offsets change when an author shortens a name. Regenerate any site map tied to the old revision.

The [same module](../../tests/sigils.rs) fell from 199 to 187 UTF-8 bytes. Both forms use 57 o200k_base tokens. The two-letter print candidate also used 57. Three fresh GPT-5.6 Luna xhigh sessions read [only the new task](../../bench/sigils/short.brief.txt) and predicted the current output correctly. All three kept the entry, passed ten inputs and preserved the trace. All returned identical programs. Each delivery used 156 prompt tokens, 68 source tokens and five prediction tokens. This supports readability in this context. It provides no evidence of a token saving.

## Entity projections

The [example](../../examples/entities/infra/entities.aivl) decides which values PostgreSQL can see. Keep `infra/entities.aivl` under separate review. An implementation agent must never gain SQL visibility by adding an index, widening a role or changing a function.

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
  status Draft | Published Exp

storage
  index workspace
```

```sh
bin/aivk teach --entity --ids --columns
bin/aivk inspect examples/entities --json
bin/aivk generate examples/entities
```

The [compiler](../../src/infra/entities.rs) resolves references in two passes and emits `schema.sql`, `storage.json`, `entities.json` and `manifest.json` under `examples/entities/build/aiv_infra`. Inspect the per-field decisions before installing anything. The [adapter](../../src/infra/native/mod.rs) checks the schema on initialization. See [compiler cases](../../tests/entity_contract.rs) and [PostgreSQL cases](../../tests/entity_storage.rs).

- `Exp` means the field appears in plaintext in this SQL projection. It grants no reader or HTTP rights. `editor_note` is omitted entirely. This projection does **not** save it elsewhere. Encrypted transaction history is a separate facility. A future paired write must commit its history and projection atomically.
- Only a primary identity or a resolved entity reference gets automatic visibility. `external_id String` stays private. `owner UserId` must reference `User.id`, inherits its SQL type and never generates a user. An arbitrary request key in an encrypted ledger still uses a keyed index. Visible IDs reveal links between rows.
- The [spelling test](../../tests/visibility_tokens.rs) adds three markers to a fixed fragment. With o200k_base and cl100k_base the original costs 29 and 28 tokens. `Exp` gives 32 and 31. Both `Expose` and `Exps` give 35 and 34. Only `Exp` is accepted. This measures spelling alone. Comprehension and repair cost remain unmeasured.
- A projection cannot mix with other infrastructure plans or a second visibility list. An unmarked field cannot be indexed. `visible status` and general `access` blocks fail with I007. Generating member or editor checks needs a trusted source of membership and a defined revocation rule.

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

A protected project currently has **one purpose**. An authenticated person may ask for their own stored email. The [Aiv rule](../../examples/privacy/src/main.aivl) can narrow that right by returning `privacy.deny()`. It cannot grant access to another person's value.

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

The [opaque types](../../runtime/privacy.gleam) provide no unwrapping function. Importing `aiv/privacy` activates a [whole-project check](../../src/privacy.rs). The entry must have the nominal signature above. All functions must be pure, including unused helpers. Printing, tracing, writing, aborting, converting the email to JSON or returning an arbitrary string fails at compile time. This also rejects harmless logs. Ordinary strings in other programs have no confidentiality label. Inspect [negative examples](../../tests/privacy.rs).

The [reader](../../runtime/privacy.erl) authenticates **every request**. It limits the voting process to one second and a maximum heap setting of 262,144 words. It verifies the bound reply against the original request, then reloads the record and credential. A change to the revision or address, revocation, timeout, malformed request or denial produces `{"error":"denied"}`. Only a successful reply contains `{"email":"a@example.invalid"}`. Timing is observable. The final checks and pipe write are separate operations. Revocation cannot retract data already delivered.

### Reproduce a protected read

Use a fresh local PostgreSQL 19 instance with separate admin and reader connections as in the [setup guide](../../README.md#run-a-postgresql-service). Create the dedicated `aiv_contact_reader` login. Supply a separate random `AIV_CONTACT_SECRET` following the [manifest](../../examples/privacy/aiv.toml). The name lives in the manifest, the value stays outside PostgreSQL. Do not mix the contact namespace with another service.

```sh
just driver
. runtime/postgres/env
bin/aivk teach --privacy --provision
bin/aivk discover main.main examples/privacy --all
bin/aivk deploy examples/privacy --postgres contacts --dry-run
# Inject the deployment URL and contact key.
bin/aivk deploy examples/privacy --postgres contacts
bin/aivk provision examples/privacy --postgres contacts
```

Pipe exactly one line such as `{"id":"r1","key":"alice","version":0,"value":{"email":"a@example.invalid"}}` followed by EOF into `provision`. The [operator path](../../runtime/contact_store.hrl) accepts an expected revision, writes a sealed frame and returns only a receipt. It never evaluates the Aiv rule. Retry the identical request after an uncertain commit. Use a new request ID with the last acknowledged version for a change.

Use a separate process with only the service URL, contact key and `AIV_IDENTITY_FILE`. Set the latter to an absolute path to a regular, single-link Unix file owned by the service user, mode 0600, at most 1 MiB. Keep every parent directory under trusted control. Use separate files and credentials per service. The digest map has no namespace field. Replace it atomically to revoke entries.

- Generate 32 random bytes per credential and encode them as 64 lowercase hexadecimal characters. Store `{"tokens":{"<digest>":"alice"}}` where the digest is lowercase hexadecimal SHA-256 of those 64 ASCII characters. Never put the original credential, a password or an email into this file.
- Run `bin/aivk audit examples/privacy --postgres contacts --deep --json` and then `bin/aivk run examples/privacy --postgres contacts`. Use a trusted local pipe with one JSON object per line, such as `{"token":"<credential>","owner":"alice"}`. The pipe adapter must bound each line to 4,096 bytes including the delimiter before buffering. Keep both streams out of logs. Never pass credentials as command arguments.
- The reader receives SELECT on the contract and ledger, with no INSERT grant or append policy. The database enforces service isolation. The trusted host enforces person-level authorization. A compromised host with the key and service login could read the namespace. There is no HTTP transport for this entry, token issuer, built-in expiry, general-purpose information flow proof or automatic protection of other services. See [authorization guidance](https://cheatsheetseries.owasp.org/cheatsheets/Authorization_Cheat_Sheet.html) and [session management](https://cheatsheetseries.owasp.org/cheatsheets/Session_Management_Cheat_Sheet.html).

The [integration tests](../../tests/privacy_postgres.rs) cover two people on a shared pipe, 20 rejected inputs between valid requests, live revocation between requests, explicit refusal, direct SQL write denial, unexpected grant detection, encrypted history and replay after an update. A separate test rotates from AES-GCM to ChaCha20-Poly1305, checks the old key fails, replays a receipt and verifies the owner can still read the email. These tests use generated credentials in an isolated database.

### Protected read measurements

Run `just postgres-privacy-bench` on the same disposable setup as the [other PostgreSQL trials](../../bench/README.md). Each round used a new process and a two-person identity file. Within a round a single client alternated a valid self request and a second valid token asking for the same owner's address. We warmed up with 32 pairs, then checked every reply and stderr across 512 measured pairs. The [observations](../../bench/postgres/dev14.json) include 1,536 validated self reads and 1,536 validated denials over a local pipe.

| Round | Self p50 / p95 in ms | Denied p50 / p95 in ms |
|---|---:|---:|
| 1, concurrent workspace tests | 2.282 / 10.620 | 0.735 / 4.449 |
| 2 | 1.969 / 2.886 | 0.624 / 0.939 |
| 3 | 2.116 / 2.714 | 0.699 / 0.913 |

The self path checks the file and reads the encrypted record twice. Cross-owner requests stop before PostgreSQL. Uniform error bodies do not make those paths indistinguishable by time. No HTTP, multi-client capacity or large-directory claim follows. Measure lookup cost with realistic identity providers and revocation latency before optimizing.

The same evidence file includes one repeat of the ordinary transaction HTTP and migration tests while other checks ran. The 1,024-row cipher change took 1,728 ms and verified 1,024 receipts. Deep audit took 1,384 ms. The HTTP and pipe workloads use different transports, operations and authorization. Their timing difference cannot isolate the cost of confidentiality.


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

The [compiler](../../src/database.rs) rejects missing settings, unsupported algorithms, inline key properties and invalid names. Both `aes-256-gcm` and `chacha20-poly1305` require a random 32-byte root key encoded as 64 hex digits. Generate it once for a given key version. Never use a password, commit the value or provide it in a prompt. Keep a recoverable copy outside the database. A syntactically valid string alone does not establish randomness. Missing or incorrect keys stop the service. Compilation, inspection and dry runs need no secret.

The [host](../../runtime/seal.hrl) uses [OTP authenticated encryption](https://www.erlang.org/doc/apps/crypto/crypto.html) on the original request before SQL. A fresh 12-byte nonce and a 16-byte authentication tag accompany the ciphertext. The scope, shape, algorithm, key version, position, two indexes and revision are authenticated. Separate labels derive the frame key, lookup key and stored confirmation from the random root using [HKDF-Expand](https://www.rfc-editor.org/rfc/rfc5869#section-2.3). The confirmation lets a service reject an incorrect key even for an empty history. It cannot decrypt a record. Never reuse root keys across deployments.

| Location | Available information |
|---|---|
| Agent and repository | Approved algorithm, non-secret key label, variable name, login and domain types |
| Trusted host | Root key during setup, derived keys, request and decoded state |
| PostgreSQL | Namespace, role, shape identifier, algorithm, key label, confirmation, two keyed equality indexes, revision, size, ciphertext and access patterns |
| Outcome trace | Operation outcome, HTTP status and duration, without record values, ids or keys |

The Kit starts [BEAM subprocesses](../../src/infra/native/mod.rs) with a small environment. The compiler and packager receive no storage credentials. Key confirmation receives the active key. Verification receives the active key and service URL. Rotation needs both keys and the deployment URL. The service drops its key and URL from the BEAM environment after opening storage. These measures reduce inheritance. They cannot guarantee erasure from memory, prevent access by a privileged OS user or protect a compromised authorized service. Direct escript launches inherit the caller's environment. Supply only the required inputs.

**Production direction.** Private environment injection is a local integration. [OWASP describes process inheritance, dump and logging risks](https://cheatsheetseries.owasp.org/cheatsheets/Secrets_Management_Cheat_Sheet.html). Prefer workload identity with an external key management service. With [envelope encryption](https://docs.cloud.google.com/kms/docs/envelope-encryption), only a wrapped data key could live beside the ciphertext. Rewrapping could change the master key without rewriting the payload. A compromised data key or a changed data cipher still requires a full rewrite. KMS support, automatic lifetime limits, authenticated HTTP clients, remote TLS and independent history checkpoints remain open. No production security certification is implied.

**Legacy SQL visibility.** Projects using `storage.toml` still use a manifest list instead of the entity form above. The separate [read adapter](../../src/infra/native/mod.rs) can only use intentionally visible SQL projections. Each column must be named once under `[encryption.visible]`, for example `books = "id title"`. New fields, missing entries and wildcards fail compilation and bundle loading. See the [example](../../examples/notebook/aiv.toml) and [boundary tests](../../tests/storage_policy.rs). Projection columns are plaintext. They are outside the managed ledger audit and migration. Keep private records in a transaction history. The file journal also encrypts records and rejects old formats. There is no file conversion tool.

## Generated PostgreSQL policies and audit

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

The [generator](../../src/db_policy.rs) creates `aiv_tx_reservations`, removes public schema and table grants, enables and forces [row security](https://www.postgresql.org/docs/19/ddl-rowsecurity.html) and binds policies to the service login and session identity. Both modes grant schema usage and reads on the contract and ledger. Only a transaction service receives INSERT on the ledger. A protected reader cannot append. The service has no UPDATE, DELETE, TRUNCATE or schema creation authority. The deployment owner retains maintenance rights. Deploying a matching plan again checks the existing installation. Drift stops deployment without a silent repair. Login creation, password issuance and retirement remain separate.

[Catalog checks](../../src/db_policy/catalog.rs) compare roles, memberships, owners, grants, tables, columns, constraints, indexes, policies and predicates. Unexpected triggers, rules or functions in the managed schema fail the audit. The check rejects access to other application tables, excessive role rights and callable user-defined definer routines. `audit` is read-only and exits unsuccessfully on findings. `--json` emits success on stdout or a diagnostic on stderr. `--deep` also scans the retained history using a read-only repeatable snapshot and reports its row count. The check does not replay business rules. Full catalog checks run at deployment, startup, migration and explicit audit. Already open pools do not continuously monitor policy changes.

Isolation is per service namespace. A caller still needs separate end-user authorization. A stolen transaction login can append invalid opaque rows and disrupt availability. A superuser can bypass row policies. A privileged administrator can delete a final revision or a whole stream, or restore a consistent older backup. Detecting all such omissions requires independently protected evidence. A valid audit describes the observed snapshot only.

## Persistence and failure

```diagram
Trusted local client | Submit stable id, key, expected version and exact proposal
Postgrex pool | Bind a write to the installed contract on one of four connections
Transaction locks | Lock the request id and then the record key using opaque indexes
Existing receipt | Replay an identical request or refuse conflicting reuse
Current state | Authenticate and decode prior state, check the proposed revision
Aiv vote | Commit the exact proposal or reject it without a write
Durable acknowledgement | Return the receipt only after PostgreSQL commits
```

The [BEAM adapter](../../runtime/postgres.hrl) calls [Postgrex](https://hexdocs.pm/postgrex/0.23.1/Postgrex.html) directly. Static statements use bound parameters and a per-connection cache. [Transaction-level locks](https://www.postgresql.org/docs/19/explicit-locking.html) coordinate processes. Collisions can delay unrelated work. The runtime verifies decoded identities after lookup. Rejected requests do not reserve an id. After an ambiguous disconnect retry the same envelope with the same id. The receipt and revision derive from the same immutable proposal.

A standalone read checks the login, session settings and key binding and obtains the latest frame in a single SELECT, using one snapshot. Version zero requires a matching contract and an absent record. Writes hold a shared contract lock through commit. A stale service rejects new requests after rotation, including lookups of unknown keys. A read already in flight can finish from its earlier snapshot. The binding enforces wire compatibility and key identity. Changed business intent can remain undetected.

With `AIV_TRACE=1` the [host](../../runtime/ledger.hrl) emits one post-transaction outcome on stderr. The [host suite](../../tests/native_host.rs) runs two packaged processes, 48 identical requests, 12 contenders, a stuck vote, rollbacks, an unavailable database and real process termination on both sides of persistence. A deferred constraint trigger forced COMMIT to fail after INSERT. The service returned 503, another connection found no row and retry committed once. This covers single-record writes on loopback. A process kill does not model power loss or loss of the server.

## Changing keys and algorithms

A manifest edit alone cannot rewrite an installed database. The Kit fails closed on a mismatch. An explicit deployment step performs the entire conversion of one managed namespace. Use an offline maintenance window.

1. Back up the database, manifest and independently held key. Rehearse a restore. Check disk and WAL capacity. Stop writers and drain reads. Run `audit --deep` with the old settings.
2. Keep the old manifest as `previous.toml`. Select a fresh `key_id`, a new `key_env` and optionally a different supported cipher in the new manifest. Keep the entry, shape and login unchanged. Supply both keys to the migration process. Never reuse a retired key version.
3. With the owner URL, run `bin/aivk migrate examples/booking --postgres reservations --from previous.toml`. The command acquires exclusive locks, validates the old binding and checks each revision in cursor batches of 16. It rebuilds both indexes, authenticates the returned record against the original bytes and replaces the contract. One transaction covers all records and the contract. The CLI reports a verified count.
4. Switch to the service URL and new key alone. Run `bin/aivk audit examples/booking --postgres reservations --deep --json`, check counts and replay a known receipt before restarting. Protect old keys while retained backups require them. [Key rotation and data re-encryption](https://docs.cloud.google.com/kms/docs/key-rotation) are separate operations.

A failure before commit rolls back the rewrite. If the connection drops during COMMIT, audit both manifests with their matching keys to determine the installed state before retrying. A post-commit catalog error requires inspection. An interrupted migration restarts from the beginning. No online switch, automatic rollback after commit, compaction, arbitrary SQL conversion or cross-namespace atomicity is promised. One update per frame and a long exclusive lock limit large installations. A future online variant needs a second versioned history, a bounded catch-up pass, an audited cutover and a recovery plan.

**Restore rehearsal.** The [backup trial](../../bench/postgres/restore.sh) streamed a real PostgreSQL 19 logical dump into a second database of the same disposable cluster. An audit without a key failed with P403. A different valid key failed with P404. The original key recovered the original response and receipt, and a second audit confirmed a single row after retry. This check covers a logical restore where the service login already exists. It does not test cluster failover or recovery of an external key store. Run `just postgres-restore` with Docker, Bash, openssl and jq.

**Trusted dev.12 import.** Retire all old processes and credentials first. Run `bin/aivk migrate examples/booking --postgres reservations --import-v1` against the original database with the new manifest, key and owner URL. The [import test](../../tests/history_import.rs) checks refusal on corruption, untouched neighboring data, two imported revisions and replay of the original receipt. Legacy CRC checks consistency only. The import removes legacy rows for the selected namespace and leaves a retired shape marker. Old pages, WAL and backups may retain plaintext. Protect and expire those copies separately.

## Historical service measurement · dev.12

[Three local rounds](../../bench/postgres/http.json) used PostgreSQL 19.0 in Docker, Postgrex 0.23.1, OTP 29, two BEAM schedulers, four connections and a single typed integer record. Each round warms 32 writes then tests 512 requests per cell with a new loopback HTTP connection per request. Unique keys avoid contention. After each round the database must contain exactly 1,056 commits including warmup. These are medians across the three rounds. Latencies are medians of the per-round p95 values.

| Clients | Operation | Requests/s | p95 ms |
|---|---|---|---|
| 1 | Commit | 403 | 3.40 |
| 1 | Replay | 788 | 1.75 |
| 1 | Read | 1,495 | 0.96 |
| 8 | Commit | 845 | 11.54 |
| 8 | Replay | 2,022 | 4.73 |
| 8 | Read | 3,937 | 2.58 |

The [initial run](../../bench/postgres/http-0.22.4.json) used Postgrex 0.22.4. Hex reported advisories on three packages. We upgraded Postgrex, DBConnection and Decimal, ran `mix hex.audit` with no listed advisories and repeated all three rounds. Background load was uncontrolled. The difference between runs cannot be attributed to the upgrade.

These numbers include the client, network, VM and database. They cannot establish a language speed advantage. Use the matching dev.12 revision to reproduce these historical numbers.

## Domain errors and positional construction

[The checked example](../../examples/errors/src/main.aivl) returns `Result(String, domain.SignupError)`. The [domain](../../examples/errors/src/domain.aivl) defines a closed union. A handler must cover both error variants and success. This lets a caller translate the domain value into a user-facing message. Library code can use a record or another concrete payload in exactly the same way.

```aiv
username name =
  name == "" -> ~e(domain.Missing)
  name == "admin" -> ~e(domain.Error("Username","reserved"))
  _ -> Ok(name)
```

Keep the labels on the declaration. Write the values in declaration order. Run `aivk discover main.username --name domain.Error` in the example project to get exactly `domain.Error(field:String,reason:String)->domain.SignupError`. The query also checks visible aliases, generic arguments and opaque boundaries. No new constructor grammar is required. `aivk teach --payload` gives a short local variant example. `aivk teach --constructor` shows a qualified call.

| Candidate | o200k_base | cl100k_base | Decision |
|---|---|---|---|
| `~e(domain.Error(field: "Username", reason: "reserved"))` | 14 | 14 | Legal when labels improve clarity |
| `~e(domain.Error("Username", "reserved"))` | 10 | 10 | Legal |
| `~e(domain.Error("Username","reserved"))` | 9 | 9 | Preferred sigil spelling for this example |
| `~e(domain.Error "Username" "reserved")` | 10 | 10 | Rejected, P003 |
| `Error(domain.Error("Username","reserved"))` | 8 | 8 | Ordinary Result constructor |
| `~e(domain.Reserved)` | 6 | 6 | Requires a corresponding dedicated variant |

The [counter](../../tests/error_forms.rs) also measures the proposed annotations and throw forms. `~e::CustomError"missing"` uses eight tokens and `~e(CustomError("missing"))` uses seven with o200k_base. `throw CustomError "missing"` would use six. Unwinding would change control flow, introduce a failure path across callers and require new effect, handler and recovery rules. The value form preserves ordinary composition. A branch can end in an error or pass it to another function. Abort remains a separate capability.

The [new T004 check](../../src/effects.rs) rejects intermediate discarded Result expressions, underscore discards and unused direct Result bindings, including shadowed bindings and unused `as` aliases. Using either name of one binding satisfies the check. `{ ~e"missing" 42 }` used to return 42. A final Result, a match and an explicit handler are valid. Authorization diagnostics retain priority. The check cannot prove the handler made the right decision, prevent wrapping a Result in an ignored container, or force an external caller to inspect the returned value.

Arity and distinct argument types are checked. Swapping two String values still type checks. [A negative example](../../tests/error_values.rs) displays the swapped result. For consequential fields, use different nominal types or a closed variant per reason. For stable product labels, prefer a variant over a free-form reason string. A lookup itself costs ten tokens for the command and thirteen for this answer. At five tokens saved per construction, a fresh lookup recovers its visible cost after five uses. If the definition is already in scope, no extra query is needed.

## Author trials and decision

For dev.12 we ran 39 fresh GPT-5.6 Luna xhigh contexts. Each author saw only their assigned brief by instruction. Authors wrote a prediction and one replacement without compiler feedback. The [sorter](../../bench/discovery/protocol.txt) used a new fixture with 32,768 frames. A [second task](../../bench/absence/protocol.txt) used 11,200 frames and an already exposed requirement. We hashed both Aiv evaluators before the initial responses and kept their bodies outside the working tree until the initial submissions were collected. This is procedural separation. The authors shared a machine, the evaluators have no independent owner and the follow-ups used exposed tasks. The benchmark cannot establish general performance or a causal effect from three trials.

The [replay](../../tests/discovery_trials.rs) runs the Aiv cases, compares all responses, verifies prompt inputs and invokes stock Go or checked Gleam on the same JSON frames. Visible tokens include brief, query spelling if needed, prediction and code. Per delivery counts all attempted text divided by passing replacements. The prediction is scored separately. Hidden reasoning, orchestration, execution, setup, library implementation, teaching outside the brief and billing are excluded. There is no provider invoice.

| Sorter · three attempts each | Correct edits | Correct prior predictions | Visible tokens per attempt | Tokens per delivered edit |
|---|---|---|---|---|
| Aiv without inventory | 1 | 0 | 527.7 | 1,583 |
| Aiv type query | 2 | 1 | 503.7 | 755.5 |
| Aiv full inventory | 3 | 0 | 770.0 | 770 |
| Checked Gleam without helpers | 0 | 0 | 638.0 | Undefined |
| Go without helpers | 3 | 1 | 527.3 | 527.3 |
| Checked Gleam with helpers | 3 | 0 | 600.3 | 600.3 |
| Go with helpers | 3 | 0 | 487.3 | 487.3 |

[All sorter observations](../../bench/discovery/results.json) include every failed draft. The last two controls repeated the original problem after the first results, with equivalent prewritten measurements. The original, hidden Gleam helper had invalid parentheses. The harness corrects that grouping to braces before evaluation and aborts on a broken helper. All prompts and authored answers are unchanged. The controls receive the matching signatures directly. This checks how much a prewritten helper library matters. It cannot isolate syntax or compare database implementations.

In the [absent-helper task](../../bench/absence/results.json) both groups delivered one of three. Four programs invented `abs` even though two of those authors saw an explicit negative query. All six predicted current behavior correctly. The extra inventory raised tokens per delivered edit from 1,308 to 1,356. A negative query alone is insufficient.

The three sigil sessions above and [nine domain-error sessions](../../bench/errors/protocol.txt) complete the 39 contexts. All nine username edits passed the [Aiv probe](../../bench/errors/probe.aivl). The three labelled sigil edits used 116 code tokens each, direct Error construction with labels used 110, and positional sigils used 96. Median total visible costs were 308, 299 and 273. Prior behavior predictions were correct in zero, one and two sessions respectively. The positional group was a follow-up. All authors received a worked example. Most wrong predictions described the requested future behavior. In future, collect the prediction before revealing the requested change.

## Storage measurements · dev.13

On this machine AES had the lower median cost for an isolated frame at every measured size. For small HTTP reads, removing round trips mattered more than that cost. For repeated submissions, both encrypted variants lost throughput at eight clients. We prefer AES for the example and keep the algorithm a mandatory deployment choice.

### End-to-end HTTP

[All final observations](../../bench/postgres/combined.json) compare dev.12 at `5f25510` with two dev.13 builds of the same typed integer service. Each used the same PostgreSQL 19 Docker instance, Postgrex 0.23.1, four pool connections, OTP 29, two schedulers and two async threads. Each of six rounds used a different order of the three variants. Each variant completed 32 warmup writes and 512 requests per cell with fresh loopback connections. Replies and a final count of 1,056 commits were checked for every run. No product database was involved.

Each cell shows median requests per second / median of the per-round p95 latencies in milliseconds. Percentages compare throughput with the dev.12 median for that operation. This series includes 55,296 measured requests.

| Clients | Operation | dev.12 plaintext | AES-256-GCM | ChaCha20-Poly1305 |
|---|---|---|---|---|
| 1 | commit | 280.5 / 5.38 | 281.5 / 5.04 (+0.4%) | 294.5 / 4.99 (+5%) |
| 1 | replay | 584.5 / 2.78 | 554.0 / 2.75 (-5.2%) | 608.5 / 2.70 (+4.1%) |
| 1 | read | 1,135.0 / 1.54 | 1,993.5 / 0.76 (+75.6%) | 1,996.0 / 0.82 (+75.9%) |
| 8 | commit | 847.0 / 12.00 | 947.0 / 10.72 (+11.8%) | 949.5 / 10.42 (+12.1%) |
| 8 | replay | 2,027.5 / 5.11 | 1,925.0 / 5.33 (-5.1%) | 1,768.5 / 5.71 (-12.8%) |
| 8 | read | 4,057.5 / 2.71 | 8,830.5 / 1.35 (+117.6%) | 7,784.5 / 1.55 (+91.9%) |

In the [first six rounds](../../bench/postgres/separate.json), eight-client read throughput dropped from 3,892.5 to 2,035.5 with AES and 1,967.5 with ChaCha. The [first implementation](../../bench/postgres/separate.patch) checked the binding separately inside a transaction. The new single-statement read beat the reference in all six final rounds for each cipher at each concurrency. The write path also combines two advisory lock calls. The comparison measures the full system, including changed SQL, policies, driver, runtime, client and background work. The initial series overlapped other work. Each series has its own control. The small commit gains varied across rounds. These medians provide neither a causal estimate of encryption alone nor a general performance claim.

### In-memory storage cost

The [frame test](../../bench/postgres/frame.escript) calls the same [seal and open functions](../../runtime/seal.hrl) as the service. It compares one encode and decode cycle, including random nonce generation, keyed indexes, metadata checks, identical JSON decoding and exact payload verification. The reference uses the prior CRC check, which offers no confidentiality. The trial excludes ingress validation, SQL, network and key setup. Six [balanced orders](../../bench/postgres/frame.json) ran on one scheduler with a repeated synthetic payload. Each cell gives the median of the six mean times in microseconds.

| Frame | CRC | AES | ChaCha |
|---|---|---|---|
| 1 KiB | 2.07 | 10.41 | 11.76 |
| 64 KiB | 61.20 | 97.41 | 152.92 |
| 512 KiB | 610.19 | 711.75 | 1,186.87 |

### Migration and verification

In [three final runs](../../bench/postgres/migration.json), each history contained 1,024 revisions with 1 KiB values. The AES to ChaCha rewrite took 1.389–1.446 seconds, median **1.394 s**. Deep verification took 1.152–1.193 seconds, median **1.186 s**. These measurements include CLI startup, compilation and verification. Every old receipt replayed and the row count remained unchanged. The earlier series before process environment isolation is retained separately. The test only covers one small history.

The complete envelopes occupied 1,104,724 bytes in plaintext and 1,133,396 bytes encrypted, exactly 28 additional bytes per frame. The two 32-byte lookup values replace the earlier variable-length identifiers. These totals exclude revision columns, database indexes, page layout, compression, transaction logs and backups. Plan production capacity from measured database sizes and rewrite pressure.

See the [reproduction procedure](../../bench/README.md) for all runs. The benchmark requires a disposable database with role creation privileges. Do not extrapolate these timings to online rotation, large histories, KMS access or a production network.

## Historical role experiment · dev.12

This earlier tenant experiment used a separate SQL fixture. The current service uses one login per namespace. Tenant-specific publication functions and independent end-user checks remain research topics. A generator mistake could affect both the database and application checks. Use an independently owned access matrix.

```diagram
Approved contract | Defines actors, scope, permitted transitions and database visibility
Aiv compiler | Checks authority and reports which rules each layer can enforce
Deployment role | Applies reviewed tables, grants, policies and narrow functions
Service role | Runs approved operations without schema ownership or migration rights
PostgreSQL | Enforces row access, transitions on visible data and atomic constraints
Independent checks | Compare expected access through the service and direct SQL
```

A separate [transactional fixture](../../bench/postgres/policy.sql) ran on PostgreSQL 19.0 with three synthetic rows and four temporary roles. It uses role-specific [row security policies](https://www.postgresql.org/docs/current/ddl-rowsecurity.html). An untrusted session setting could not change the authorized tenant. The test switched roles in one administrative session. It did not test authentication or pool isolation.

| Acting role | Observed result |
|---|---|
| Service A | Saw one row. Direct UPDATE and TRUNCATE failed. A publishing function changed its draft once. Another tenant's id and the repeated call changed nothing. |
| Reader B | Saw its two unchanged drafts and could not call the function. |
| Ordinary table owner | Saw no rows with FORCE RLS and no matching policy. The owner still has DDL authority. |
| Bootstrap administrator | Saw all three rows and exactly one published record. |

The fixture rolled back. The cluster retained no probe roles or schema. Reproduce in a fresh disposable cluster as its bootstrap administrator with `psql -X -v ON_ERROR_STOP=1 -f bench/postgres/policy.sql`. No setup privileges belong to the production service. This per-tenant role experiment is a reference for correctness. It does not settle the deployment model for a large tenant count.

Use [grants](https://www.postgresql.org/docs/current/ddl-priv.html) and constraints before procedural code. Include tenant identity in scoped uniqueness and references. Prefer invoker rights. The fixture uses a [definer function](https://www.postgresql.org/docs/current/sql-createfunction.html) owned by a non-login role limited to one tenant and one column, with a fixed trusted search path and no public execution. Use triggers sparingly for transaction-bound invariants that constraints and explicit operations cannot express. Keep external effects out of triggers. Recheck the installed catalog against the approved plan after deployment and reject excessive privileges.

A database that cannot decrypt a document cannot verify its private business fields. A compiler should reject a request for independent database enforcement when it lacks a safe representation. Never publish a projection implicitly. A compromised service can still misuse privileges or leak data that it may legitimately decrypt. A database administrator can still change access rules, destroy rows or restore old data. Keep decryption authority, audit evidence and tested recovery copies independently protected. Dev.14 tests protected self reads, replay and unexpected grants. Cross-tenant membership and authenticated HTTP pool reuse remain open.

## Release verification

The dev.14 workspace passed 4,053 tests. The Kit and transition packages account for 350. The core and supporting crates account for 3,703, including inherited tests. We also ran the four checks skipped by default, covering the saved author replay, HTTP, migration and the new protected pipe measurement. A separate `just postgres-restore` run restored an ordinary booking history into a second database. Missing and incorrect keys failed. The original key recovered the record and retry receipt with exactly one stored revision. No fresh model trials or private application ports were used for this release. The new evidence concerns storage layout and controlled release of one protected type.

The dev.13 workspace run passed 4,037 tests with zero failures. The Kit and transition packages account for 334. The compiler core and supporting crates account for 3,703, including inherited tests. We ran the three checks skipped by default separately. The saved author trials passed their replay checks, all 36 PostgreSQL HTTP runs verified the expected commit counts and both sets of migration measurements verified every receipt. A replay checks the recorded outcomes, including failed submissions. No new author sessions were used for this release. The logical restore, environment isolation, formatter, Clippy and interactive guide checks also passed.

In dev.13 a separate private publication trial with a restricted login, AES and a temporary PostgreSQL 19 cluster matched all 61 expected HTTP replies on loopback. Forty-eight concurrent submissions of one draft created a single revision. Publication created the second revision. Both receipts and the final record survived a forced process kill. Deep audit verified both revisions. This exercise covers one workflow. The private application and its fixtures are outside this repository.

## Decision record and roadmap

The complexity the agent must understand should remain bounded by the contracts needed for the current edit. Derive a decision when the contract determines it unambiguously. Let the agent choose the domain implementation while the compiler constrains authority and verifies stated guarantees.

1. The repeated problems are invented dependencies, silently discarded failures, hand-written service boundaries and accidental database visibility.
2. Discovery filters authorized signatures. Typed votes bind exact writes. Neither establishes semantic correctness.
3. D003 fixes selectors, D004 explains an invalid service type, P005 shows a spelling repair, T004 directs the agent to handle the result and P401–P407 distinguish storage configuration, access, verification and migration failures. I007 identifies an invalid projection. P410 rejects an invalid protected program or invocation. P411 reports a failed protected operation.
4. Type layout, payload decoding, retry keys and atomic receipt construction are mechanical. The product owner still decides business outcomes, identity, replay scope and conflict policy.
5. Call discovery belongs in the Kit. The type checker supplies nominal identity. The runtime owns persistence. A library with a comparable checker remains a viable alternative.
6. Context narrowed and positional construction saved visible tokens. Aiv still lost on delivered sorter cost against both controls with helpers. The language has no demonstrated overall advantage.
7. The test suite checks observed effects and durable state. Further product evidence requires an independent evaluator, an inaccessible reference, a new requirement and provider usage accounting.
8. Keep the compact spelling and typed boundary. Reconsider them if new tasks show more mistakes or excessive maintenance cost. The entity vocabulary has a single exposure marker. Keep it only if fresh tasks confirm that agents understand its consequences. Avoid further grammar variants until a controlled trial identifies a concrete benefit.

**Next work.** Run a pre-change observation before the model sees the requested feature. Test digest-bound typed operation catalogs during editing. Measure cost across initial work, repair, deployment and changes. For services, bind a verified caller to each HTTP operation, test membership revocation on pooled connections and prove atomic writes of encrypted records and approved projections before deriving any general access syntax. Continue with external key custody, independent checkpoints, large online migration trials, verified schema migration, multi-record invariants and database failover tests. No full application migration or general language superiority is claimed.

Use `just bench-check` for saved model submissions and `just test` for the workspace with a disposable PostgreSQL instance. Rebuild the interactive source book with `just docs` and verify it with `just docs-check`. The [current tooling](../../justfile) supersedes every historical reproduction command.
