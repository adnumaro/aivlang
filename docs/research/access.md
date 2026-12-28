# Authenticated document access

> **Frozen at 0.3.0-dev.15.** This chapter describes that version and gets no more changes. For the current version read [Access and roles](../guide/pages/access-and-roles.md).

Compare [field visibility](Aiv-tour.html#tour-postgres-reads), [owner-scoped creation](Aiv-tour.html#tour-postgres-private) and [publication](Aiv-tour.html#tour-publication) in the offline tour. Each lesson includes the full manifest and a checked service route.

In the 0.3.0-dev.15 review application, a member can read a draft's title, an editor can publish the approved revision and only the owner can change its text. The [review application](https://github.com/adnumaro/aivlang/blob/v0.3.0-dev.15/examples/review/src/review.aivl) decides whether the title and content are nonempty. The generated host handles identity, permissions, persistence and retries. This profile requires encrypted storage. See [network deployment](transport.md) before connecting to a remote database.

In a [shared browser form](ssr.md#edit-together), an editor can also submit changes to checked member fields. This permission does not apply to a full-record PUT. Cursor positions expire and are isolated by record, active grant epoch and revision.

For a fresh guarded project, the [online issuer](issuer.md) can order revocation with in-flight operations. The [publication tests](publication.md) cover concurrent editors, policy activation and lost replies. An active directory check alone cannot establish issuer availability.

Upgrade every reader before writing the protected publication format. A published value without the publication mark cannot attest to intent. See the [upgrade boundary](release.md#upgrade-an-existing-service).

## What the compiler checks

The [domain](../../examples/review/src/domain.aivl) defines a `Document` with fields `status`, `title` and `content`. The [manifest](../../examples/review/aiv.toml) adds this contract.

```toml
[access]
publish = "status"
minimum = 2
read = { status = "member Exp", title = "member", content = "editor" }
```

| Field | Member | Editor | Owner | Plaintext in SQL |
|---|---|---|---|---|
| status | Yes | Yes | Yes | Yes |
| title | Yes | Yes | Yes | No |
| content | No | Yes | Yes | No |
| Omitted from `read` | No | No | Yes | No |

These read rules apply to drafts and publications alike. A grant covers the whole top-level field, including any nested values. Avoid placing private data inside a member-readable object.

A service can further restrict each query to an [explicit field selection](web.md#generate-the-query-record). A grant to read a field does not add it to a query. Check both `access.policy` and `web.queries` before activation. A changed nominal type or selection can invalidate the directory even if the request and response still look the same.

The [access checker](../../tools/cli/src/access.rs) requires a [typed transaction](../../tools/cli/src/typed_vote.rs) and pure application modules. It checks field names, role labels and the exact two tags `Draft` and `Published` for the publication field. Pair `publish` with a `minimum` from 1 to 64. Omit both to allow owner writes without a publication transition. Invalid access contracts produce `P420`. Type or effect checks can fail earlier.

A guarded entry can use a Boolean predicate such as `main next Document = next.title != "" && next.content != ""`. The review example uses the three-argument vote and [single-use transaction handle](protocol.md) so the rule can also inspect the key and previous value. The host supplies the complete typed record to the rule. It keeps credentials and grants out of the rule and filters read replies itself. This limits direct outputs. An observable vote or its timing can still reveal information.

## Group approved reads by role

Put each approved top-level field under its least privileged reader. The [web starter](starter.md) uses this contract.

```toml
[access]
member = ["title", "status", "effort"]
owner = ["notes"]
```

An editor can also read member fields. An owner can read all fields. Omit unused lists. Unlisted fields stay owner-only. Keep an explicit owner decision when converting a reviewed map. Removing it changes the policy fingerprint even though the current reader set stays the same.

The [review example](../../examples/review/aiv.toml) uses the longer map from field to role. These lists grant the same reads and keep the quorum and the separate approval for a plaintext copy of the status.

```toml
[access]
publish = "status"
minimum = 2
member = ["status", "title"]
editor = ["content"]
sql_plaintext = ["status"]
```

The [manifest parser](../../compiler/transition/src/manifest.rs) expands the lists to the existing field map before checking any application code. A name in `sql_plaintext` must also have an explicit role. The resulting entry carries `Exp`. Omit this list to keep every field encrypted. A new field, a query selection, a room or a read in an Aiv function can never supply an approval.

Keep existing `read` maps or replace the entire map in one reviewed change. P427 rejects mixed forms, empty lists, paths, wildcards, duplicates, overlaps and unbound SQL fields. Run `aivk teach --error P427` and restore the approved lists. P420 still checks the record and exposure types. Invalid TOML or unknown keys can fail earlier with A000.

Use `aivk inspect PROJECT --json` to compare `access.read`, `access.sql_plaintext`, `access.policy`, the transaction shape and the web contract. Reordering a role list preserves the read map. The raw input changes, so refresh scoped tickets after review. [Paired checks](evidence.md#grouping-read-approvals) cover the activation boundary. An operator must retain the approved snapshot and directory separately from the service author.

**Record services** bind the exact manifest bytes to each write rule. Under `web.records`, even regrouping the same reads or reordering a list changes the rule and directory policy. [Activate the new rule](records.md#activate-a-new-rule) before serving requests with the revised manifest.

## Who can publish

```diagram
Authenticate | Parse the request and validate a directory snapshot for the namespace and policy.
Authorize | Lock the SQL contract and check the digest. Resolve the bearer and role in owner, editor, member order.
Serialize | Lock the request ID and record key. Restrict retries to the original actor with a current grant.
Check | Require the current draft revision. Exclude its author and the current owner from publication and quorum.
Vote | Replace only the stored status, check the Aiv rule and append the encrypted command on acceptance.
Recheck | Reopen the directory and require identical bytes and scope. Release the database lock at transaction end.
```

The [host](../../packages/server/access.hrl) accepts full draft writes only from the owner. Each encrypted revision contains a reference derived from the namespace, record key and authenticated actor. Clients cannot supply this reference. It stays out of the vote, SQL projection, read reply and receipt. Inspect `.access.writer` and `.access.receipts` for the enforced policy.

A publication request has exactly `id`, `key`, `version` and `publish: true`. The editor cannot resubmit or replace private fields. The host requires a positive current version, a draft and a grant whose `revision` equals that version. Publication is terminal in this profile.

**Authorship follows the draft revision.** The host counts distinct names present in both `approvals` and `editors`. It excludes the author of that draft and the current owner. Neither can publish, even with enough independent reviews. Another editor can publish without being an approver. If Alice transfers a draft to Dana, both are excluded. Once Dana saves a new revision, Alice can participate as an editor. The new revision requires fresh approvals.

**Receipts follow the authenticated actor.** After an uncertain response, retry the same command with the same request ID. The original actor must still have the appropriate role on that record. A replacement token for that actor works. Another owner or editor cannot collect the receipt. An authorized replay returns the prior receipt before a new quorum or application vote is evaluated. Use unique request IDs across the namespace.

## Two different disclosure decisions

`member` controls application replies. `Exp` independently authorizes a plaintext SQL copy. Even `owner Exp` would disclose the field to a database reader. The compiler allows `Exp` on `String`, `Bool`, `Int` and fieldless enums. Review `.storage.sql_plaintext` in `aivk inspect examples/review --json` before deployment and in `audit --json` afterward.

The [PostgreSQL host](../../packages/server/postgres.hrl) writes the complete authenticated ciphertext and the selected JSON text in the same row. Here `visible` contains only `status`. Opening a frame recomputes that projection and requires an exact match. Deep audit, rotation and [local dispatch](dispatch.md) also check it. SQL readers can observe historical statuses, revisions, sizes and equality patterns. Protect backups accordingly.

The [runtime](../../tools/cli/src/runtime.rs) binds storage to the guarded format, record shape and exposed fields. Use a fresh namespace for the guarded format with sealed authorship (`aiv/access v2`). Key rotation preserves existing authorship. It cannot supply missing authorship for an earlier format or change field exposure. Those changes require a separate migration.

Changing only the quorum preserves history but changes the policy digest. Review the new digest and activate the directory using the matching build. An older host with a stale local copy loses authority at activation. The digest covers the policy format version, access declaration and record shape. Review changes to the Aiv rule separately.

## Activate a directory

Every new `[access]` namespace starts at epoch zero with all requests disabled. The operator validates **all** records and pins the SHA-256 digest of the exact file bytes to the SQL contract. PostgreSQL sees the epoch and equality of snapshots. The file, bearer values and identities stay outside that contract. Changing whitespace requires activation too. No extra annotation or round trip is needed on the request path.

```diagram
Operator | Stage a private file matching the namespace and policy. Read the expected epoch from audit.
Service first | Take ACCESS SHARE on the contract. Read the binding in a fresh snapshot. Keep the lock through commit or rollback.
Operator next | ACCESS EXCLUSIVE waits for those operations. Match the old epoch and advance it with the new digest or disable.
Operator first | A queued service reads the updated binding after acquiring its lock. An old directory gets the uniform denial even on replay.
```

Use the deployment login and ledger key only in the operator process. Set `AIV_IDENTITY_FILE` there to the staged file. Replace each service copy atomically with the same bytes. Either distribution order can briefly deny requests. The [operator commit](../../packages/postgres/src/policy.rs) is the local revocation point. A file replacement alone cannot revoke another host. This uses [PostgreSQL table locks](https://www.postgresql.org/docs/19/explicit-locking.html) and a separate [Read Committed](https://www.postgresql.org/docs/19/transaction-iso.html) statement after the wait. The service has SELECT on the contract. A change waits for the entire namespace, even unrelated documents.

```sh
# Operator with the reviewed file, key and admin URL
bin/aivk grants examples/review --postgres chapters --expect 0
# Emergency stop at epoch one, including when the file is unavailable
bin/aivk grants examples/review --postgres chapters --expect 1 --disable
# A service account can inspect the resulting epoch and enabled flag
bin/aivk audit examples/review --postgres chapters --json
```

`grants` returns the new epoch and enabled flag. A stale expectation fails. After a timeout or missing reply, check `audit --json` and coordinate with the operator before retrying. The default audit reports the enabled flag and epoch at its snapshot without inspecting a local file. Re-enabling requires a validated file and the latest epoch. Rotating a key preserves both grant columns.

**Upgrading a 0.2.0-dev.15 guarded namespace.** Stop old hosts and workers, back up the ledger and keys, verify the old history and retain the same manifest. Run `bin/aivk deploy examples/review --postgres chapters --upgrade-access` as owner. This checks the old catalog and key, adds the two columns disabled, and changes the SQL protocol binding in one transaction. Old services expect the previous binding. The sealed frames and inbox identity are unchanged. Verify with `audit --deep`, activate with `--expect 0` and restart matching hosts. [Upgrade test](../../tools/cli/tests/grant_upgrade.rs). This procedure cannot convert an earlier history without authorship.

## Verify the local directory

After activation, run this check in the intended service environment with `AIV_DATABASE_URL`, the configured key and the same private `AIV_IDENTITY_FILE` the host will read.

```sh
bin/aivk audit examples/review --postgres chapters --active --json
bin/aivk audit examples/review --postgres chapters --active --deep --json
```

`--active` asks the same validator used by `grants` to check this file. Its exact bytes must match the enabled binding for this namespace. Success adds `active_directory_match: true`. The report keeps the epoch and enabled state and omits the fingerprint. P422 means the match could not be established. Check the epoch without `--active` and confirm which copy the operator approved. Never activate a local file just to clear the error.

The Kit checks the catalog before reading the file and again afterwards. Both bindings must match and the grant epoch must stay fixed. With `--deep` the Kit reads the file on both sides of the history scan, inside these catalog checks. A rotation back to the original bytes still advances the epoch. The Kit does not hold a database lock across the scan. These samples cannot detect a file temporarily swapped between reads, check other processes, prove who approved the file or predict future changes.

## Reproduce the review

### Prepare a disposable database

Follow the [PostgreSQL setup](../../README.md#run-a-postgresql-service) using PostgreSQL 19, a fresh namespace `chapters` and a separate `aiv_review` login with `NOINHERIT`. Supply `AIV_EDITORIAL_KEY` as 32 random bytes encoded in 64 hex digits. Keep a recoverable copy outside PostgreSQL. From the repository root, use Bash with tracing disabled.

```sh
just build
bin/aivk inspect examples/review --json
# The example holds no private name. For your own project see terms.md.
AIV_PRIVATE_TERMS=none bin/aivk deploy examples/review --postgres chapters --dry-run
# Inject the key and AIV_ADMIN_DATABASE_URL for deployment.
AIV_PRIVATE_TERMS=none bin/aivk deploy examples/review --postgres chapters
unset AIV_ADMIN_DATABASE_URL
# Inject AIV_DATABASE_URL for aiv_review and retain the same key.
bin/aivk audit examples/review --postgres chapters --deep --json
```

### Prepare the identity file

The [identity reader](../../packages/server/identity.hrl) requires an absolute Unix path to a regular file owned by the effective service user with mode `0600`, one hard link and a size of 1 byte to 1 MiB. Keep it outside the repository in a trusted directory. Use atomic replacement in the same directory. Symlinked path components are rejected apart from specific macOS system aliases.

This synthetic fixture uses `jq` and OpenSSL. Each bearer is 64 lowercase hex characters. Hash those ASCII characters without a trailing newline. Store only the lowercase SHA-256 digest. The directory uses the exact namespace, inspected policy digest, token map and record grants. Identifiers use 1–128 ASCII letters, digits or `._:-`.

```bash
set +x
set -euo pipefail
umask 077
work=$(mktemp -d /tmp/aiv-review.XXXXXXXX)
export AIV_IDENTITY_FILE="$work/identity.json"
policy=$(bin/aivk inspect examples/review --json | jq -er '.access.policy')
owner_token=$(openssl rand -hex 32)
editor_token=$(openssl rand -hex 32)
member_token=$(openssl rand -hex 32)
review_digest() {
  printf '%s' "$1" | openssl dgst -sha256 -r | cut -d ' ' -f1
}
review_grant() {
  cat > "$work/next" <<JSON
{
  "namespace":"chapters",
  "policy":"$policy",
  "tokens":{
    "$(review_digest "$owner_token")":"alice",
    "$(review_digest "$editor_token")":"bob",
    "$(review_digest "$member_token")":"reader"
  },
  "records":{"k":{
    "owner":"alice","members":["reader"],"editors":["bob","cam"],
    "revision":$1,"approvals":$2
  }}
}
JSON
  mv "$work/next" "$AIV_IDENTITY_FILE"
}
review_grant 0 '[]'

# In the separate operator environment, with the same identity file
bin/aivk grants examples/review --postgres chapters --expect 0
```

### Save, review and retry

Run `review_grant` and `review_request` in the fixture shell. Run each `grants` command separately in the operator environment against the file just written. Each pipe line starts with the bearer, one space and the JSON request. Keep bearer values out of command arguments and logs.

```bash
review_request() {
  printf '%s %s\n' "$1" "$2" | bin/aivk run examples/review --postgres chapters
}
review_request "$owner_token" '{"id":"save1","key":"k","version":0,"value":{"status":"Draft","title":"First","content":"Notes"}}'
review_request "$member_token" '{"key":"k"}'
publication='{"id":"publish1","key":"k","version":1,"publish":true}'
review_grant 1 '["bob","bob"]'
bin/aivk grants examples/review --postgres chapters --expect 1
review_request "$editor_token" "$publication"
review_grant 1 '["bob","cam"]'
bin/aivk grants examples/review --postgres chapters --expect 2
review_request "$editor_token" "$publication"
review_request "$editor_token" "$publication"
bin/aivk audit examples/review --postgres chapters --deep --json
```

Expect version 1 for the draft, a member response without `content` and `{"error":"denied"}` for duplicate approvals. The final two publications return the same version 2 receipt. Deep audit should report two history rows.

### Use the same grants over HTTP

The following protocol describes a service without `[web]`. Opting into [resource routes](web.md) replaces the HTTP path and requires a newly activated directory matching the new policy digest.

Run `bin/aivk serve examples/review --postgres chapters --port 0` with the same service environment. Use the printed loopback address and exact port. An authenticated client sends HTTP/1.1 `POST /` with `Host: 127.0.0.1:PORT`, `Content-Type: application/json`, the byte count in `Content-Length` and `Authorization: Bearer TOKEN`. The body contains just the JSON request. The [transport](../../packages/server/ledger.hrl) accepts at most 1 MiB and closes the connection after each response. This local connection carries plaintext.

The guarded handler returns HTTP 403 with `{"error":"denied"}` for missing authority, rejected votes and transaction failures. Malformed HTTP can return 400. A denial alone cannot diagnose the underlying cause. With `AIV_TRACE=1` the server reports transaction outcome, status and elapsed microseconds. Check the [private outcome](observability.md#why-a-403-cannot-pass-an-acceptance-test-on-its-own) and durable state. Use deep audit to investigate storage integrity.

## What the tests establish

Run `just postgres-grants-bench` with Docker for an isolated two-host exercise. Each host processes one probe at a time so the private event can be attributed to that probe. The client records start and finish around HTTP exchange. `after` counts requests started after successful CLI exit. `during.late_200` separates a successful request that started earlier and returned later. The [results](evidence.md#verification-for-this-snapshot) do not equate CLI duration with database lock time.

For the database tests, supply `AIV_TEST_DATABASE_URL` for a disposable loopback database whose test administrator can create schemas and roles. Use the same OTP installation as the server Kit.

```sh
cargo test --locked --test advice --test access_postgres --test dispatch
```

- [Compiler tests](../../tools/cli/tests/advice.rs) reject invalid roles, fields, thresholds and predicate types.
- [HTTP tests](../../tools/cli/tests/access_postgres.rs) cover stale approvals, field substitution, stricter quorum, receipt recovery and revocation during a blocked insert. They rotate five rows from AES-256-GCM to ChaCha20-Poly1305 and check that tampering with `visible` blocks the affected read and deep audit.
- The authorship test transfers two drafts and edits one. It checks which author may participate on each revision, rotates the ledger key and cipher, renews credentials, reassigns a token to a different editor and removes a record grant. Matching roles alone cannot recover someone else's receipt.
- [Dispatch tests](../../tools/cli/tests/dispatch.rs) exercise authenticated pipe input and derive one local inbox item from the accepted publication. Dispatch requires separate installation and execution.

## Limits of trust

The operator attests the grants and approvals. Keep actor identifiers stable and never recycle them. The host checks declared names and revisions. It cannot verify that people actually reviewed those bytes or detect one person behind multiple identifiers. An editor's approval can count without a live bearer. Token issuance, expiry, SSO verification and evidence of consent belong to the identity provider.

The [database policies](../../packages/postgres/src/policy.rs) isolate the service account. End-user filtering runs in the trusted host. Local activation does not order an external issuer's changes or prevent an already committed reply from arriving later. It does not retract inbox work. A compromised host holding the key can see the record. Deep audit checks persisted data and deployment controls. It cannot certify the identity directory, recover deleted history or prove the business rule correct.
