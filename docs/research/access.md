# Authenticated document access

In the 0.2.0-dev.15 preview, a member can read a draft's title, an editor can publish the approved revision and only the owner can change its text. The [review application](../../examples/review/src/review.aivl) decides whether the title and content are nonempty. The generated host handles identity, permissions, persistence and retries. This profile requires encrypted PostgreSQL on loopback.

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

The [access checker](../../src/access.rs) requires a [typed transaction](../../src/typed_vote.rs) and pure application modules. It checks field names, role labels and the exact two tags `Draft` and `Published` for the publication field. Pair `publish` with a `minimum` from 1 to 64. Omit both to allow owner writes without a publication transition. Invalid access contracts produce `P420`. Type or effect checks can fail earlier.

A guarded entry can use a Boolean predicate such as `main next:domain.Document = next.title != "" && next.content != ""`. The review example uses the three-argument vote and [single-use transaction handle](protocol.md) so the rule can also inspect the key and previous value. The host supplies the complete typed record to the rule. It keeps credentials and grants out of the rule and filters read replies itself. This limits direct outputs. An observable vote or its timing can still reveal information.

## Who can publish

```diagram
Authenticate | Match the bearer digest and load the grant for this namespace, policy and record.
Authorize | Resolve owner, editor or member in that order. Verify the database contract.
Serialize | Lock the request ID and record key. Restrict retries to the original actor with a current grant.
Check | Require the current draft revision. Exclude its author and the current owner from publication and quorum.
Vote | Replace only the stored status, check the Aiv rule and append the encrypted command on acceptance.
Recheck | Reopen the directory and require the same actor, role and record grant before commit.
```

The [host](../../runtime/access.hrl) accepts full draft writes only from the owner. Each encrypted revision contains a reference derived from the namespace, record key and authenticated actor. Clients cannot supply this reference. It stays out of the vote, SQL projection, read reply and receipt. Inspect `.access.writer` and `.access.receipts` for the enforced policy.

A publication request has exactly `id`, `key`, `version` and `publish: true`. The editor cannot resubmit or replace private fields. The host requires a positive current version, a draft and a grant whose `revision` equals that version. Publication is terminal in this profile.

**Authorship follows the draft revision.** The host counts distinct names present in both `approvals` and `editors`. It excludes the author of that draft and the current owner. Neither can publish, even with enough independent reviews. Another editor can publish without being an approver. If Alice transfers a draft to Dana, both are excluded. Once Dana saves a new revision, Alice can participate as an editor. The new revision requires fresh approvals.

**Receipts follow the authenticated actor.** After an uncertain response, retry the same command with the same request ID. The original actor must still have the appropriate role on that record. A replacement token for that actor works. Another owner or editor cannot collect the receipt. An authorized replay returns the prior receipt before a new quorum or application vote is evaluated. Use unique request IDs across the namespace.

## Two different disclosure decisions

`member` controls application replies. `Exp` independently authorizes a plaintext SQL copy. Even `owner Exp` would disclose the field to a database reader. The compiler allows `Exp` on `String`, `Bool`, `Int` and fieldless enums. Review `.storage.sql_plaintext` in `aivk inspect examples/review --json` before deployment and in `audit --json` afterward.

The [PostgreSQL host](../../runtime/postgres.hrl) writes the complete authenticated ciphertext and the selected JSON text in the same row. Here `visible` contains only `status`. Opening a frame recomputes that projection and requires an exact match. Deep audit, rotation and [local dispatch](dispatch.md) also check it. SQL readers can observe historical statuses, revisions, sizes and equality patterns. Protect backups accordingly.

The [runtime](../../src/runtime.rs) binds storage to the guarded format, record shape and exposed fields. Use a fresh namespace for the guarded format with sealed authorship (`aiv/access v2`). Key rotation preserves existing authorship. It cannot supply missing authorship for an earlier format or change field exposure. Those changes require a separate migration.

Changing only the quorum preserves history but changes the policy digest. Review the new digest, replace the directory and serve the matching build. Old hosts reject requests against the new policy. The digest covers the policy format version, access declaration and record shape. Review changes to the Aiv rule separately.

## Reproduce the review

### Prepare a disposable database

Follow the [PostgreSQL setup](../../README.md#run-a-postgresql-service) using PostgreSQL 19, a fresh namespace `chapters` and a separate `aiv_review` login with `NOINHERIT`. Supply `AIV_EDITORIAL_KEY` as 32 random bytes encoded in 64 hex digits. Keep a recoverable copy outside PostgreSQL. From the repository root, use Bash with tracing disabled.

```sh
just build
just driver
. runtime/postgres/env
bin/aivk inspect examples/review --json
bin/aivk deploy examples/review --postgres chapters --dry-run
# Inject the key and AIV_ADMIN_DATABASE_URL for deployment.
bin/aivk deploy examples/review --postgres chapters
unset AIV_ADMIN_DATABASE_URL
# Inject AIV_DATABASE_URL for aiv_review and retain the same key.
bin/aivk audit examples/review --postgres chapters --deep --json
```

### Prepare the identity file

The [identity reader](../../runtime/identity.hrl) requires an absolute Unix path to a regular file owned by the effective service user with mode `0600`, one hard link and a size of 1 byte to 1 MiB. Keep it outside the repository in a trusted directory. Use atomic replacement in the same directory. Symlinked path components are rejected apart from specific macOS system aliases.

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
```

### Save, review and retry

Use the same shell. Each pipe line starts with the bearer, one space and the JSON request. Keep bearer values out of command arguments and logs.

```bash
review_request() {
  printf '%s %s\n' "$1" "$2" | bin/aivk run examples/review --postgres chapters
}
review_request "$owner_token" '{"id":"save1","key":"k","version":0,"value":{"status":"Draft","title":"First","content":"Notes"}}'
review_request "$member_token" '{"key":"k"}'
publication='{"id":"publish1","key":"k","version":1,"publish":true}'
review_grant 1 '["bob","bob"]'
review_request "$editor_token" "$publication"
review_grant 1 '["bob","cam"]'
review_request "$editor_token" "$publication"
review_request "$editor_token" "$publication"
bin/aivk audit examples/review --postgres chapters --deep --json
```

Expect version 1 for the draft, a member response without `content` and `{"error":"denied"}` for duplicate approvals. The final two publications return the same version 2 receipt. Deep audit should report two history rows.

### Use the same grants over HTTP

Run `bin/aivk serve examples/review --postgres chapters --port 0` with the same service environment. Use the printed loopback address and exact port. An authenticated client sends HTTP/1.1 `POST /` with `Host: 127.0.0.1:PORT`, `Content-Type: application/json`, the byte count in `Content-Length` and `Authorization: Bearer TOKEN`. The body contains just the JSON request. The [transport](../../runtime/ledger.hrl) accepts at most 1 MiB and closes the connection after each response. This local connection carries plaintext.

The guarded handler returns HTTP 403 with `{"error":"denied"}` for missing authority, rejected votes and transaction failures. Malformed HTTP can return 400. A denial alone cannot diagnose the underlying cause. With `AIV_TRACE=1` the server reports transaction outcome, status and elapsed microseconds. Use deep audit to investigate storage integrity.

## What the tests establish

For the database tests, supply `AIV_TEST_DATABASE_URL` for a disposable loopback database whose test administrator can create schemas and roles. Use the driver environment loaded above.

```sh
cargo test --locked --test advice --test access_postgres --test dispatch
```

- [Compiler tests](../../tests/advice.rs) reject invalid roles, fields, thresholds and predicate types.
- [HTTP tests](../../tests/access_postgres.rs) cover stale approvals, field substitution, stricter quorum, receipt recovery and revocation during a blocked insert. They rotate five rows from AES-256-GCM to ChaCha20-Poly1305 and check that tampering with `visible` blocks the affected read and deep audit.
- The authorship test transfers two drafts and edits one. It checks which author may participate on each revision, rotates the ledger key and cipher, renews credentials, reassigns a token to a different editor and removes a record grant. Matching roles alone cannot recover someone else's receipt.
- [Dispatch tests](../../tests/dispatch.rs) exercise authenticated pipe input and derive one local inbox item from the accepted publication. Dispatch requires separate installation and execution.

## Limits of trust

The operator attests the grants and approvals. Keep actor identifiers stable and never recycle them. The host checks declared names and revisions. It cannot verify that people actually reviewed those bytes or detect one person behind multiple identifiers. An editor's approval can count without a live bearer. Token issuance, expiry, SSO verification and evidence of consent belong to the identity provider.

The service rereads the file before returning from the transaction callback. A revocation after that final check can race with commit. File replacement and PostgreSQL commit are separate operations. The [database policies](../../src/db_policy.rs) isolate the service account. End-user filtering runs in the trusted host. A compromised host holding the key can see the record. Deep audit checks persisted data and deployment controls. It cannot certify the identity directory, recover deleted history or prove the business rule correct.
