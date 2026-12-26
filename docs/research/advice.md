# Reviewing a requirement before writing code

Suppose a sign-in provider stops returning an email address. Should an existing person lose their account? The compiler cannot infer the answer from a String. The Kit can check whether the declared product rule has that consequence, even before a program exists.

## Read the warning

```sh
bin/aivk teach --spec --identity
bin/aivk advise examples/review --strict --json
bin/aivk advise examples/review/unsafe.toml
bin/aivk advise --explain ID02
```

The [unsafe specification](../../examples/review/unsafe.toml) deliberately fails. Its linking policy lets a recycled email address identify a different person. The named decision, risk, witness and recommended action let an agent ask a precise question. `--explain` works without a project. A normal review blocks on errors. `--strict` also blocks on warnings. A blocked review exits unsuccessfully with S003. Parse errors use S001 and avoid echoing raw input.

The [rules](../../tools/cli/src/advice.rs) cover identity (ID01–ID12), publication (PUB01–PUB06) and delivery or disclosure choices for a document (DOC01–DOC02). The comparison with a baseline adds ID13, ID14, PUB07, DOC03, DOC04 and SPEC01. These IDs identify findings. The roadmap's PUB-01 through PUB-03 identify acceptance requirements. A passing review covers only declared choices. It cannot test a provider or guarantee that the implementation honors them.

## Which identity to use

| Decision | Recommended default | Why |
|---|---|---|
| Internal ownership | Immutable, non-reassigned local user ID | Nicknames and addresses can change hands |
| Federated login | Validate the provider response and map the issuer and subject pair to that ID | An email claim can be absent or reused |
| Local password | Use a maintained password hashing library with Argon2id and a fresh salt | Verification should not require recovering a password |
| Contact address | Omit it unless needed. Verify control and encrypt retained addresses | A copied database or backup should disclose as little as possible |
| Login by alias | Allow a nickname or a verified address when product needs it | An alias is a lookup choice. It supplies no proof of identity |
| Recovery and linking | Prove control, rate-limit requests and use generic responses | Matching an address alone is insufficient to join accounts |

See [OpenID Connect identifiers](https://openid.net/specs/openid-connect-core-1_0.html#ClaimStability), [optional claims](https://openid.net/specs/openid-connect-core-1_0.html#ScopeClaims), [OWASP authentication guidance](https://cheatsheetseries.owasp.org/cheatsheets/Authentication_Cheat_Sheet.html) and [password storage](https://cheatsheetseries.owasp.org/cheatsheets/Password_Storage_Cheat_Sheet.html). These are deployment decisions. The current [identity directory](access.md) trusts a local operator. Aiv does not implement a password verifier, OIDC provider, account-linking workflow or encrypted email search. Never put real passwords, bearer values or signing keys in a specification.

## Distinguish two policies

The [reviewed example](../../examples/review/product.toml) separates prose and explicit choices. `aivk advise NEW --against OLD --json` searches a finite approval model. It varies independent votes, repeated votes, author participation and freshness up to 64 votes. A changed decision includes a witness. `same_in_model` is limited to these cases. It says nothing about delivery, access, authentication or an arbitrary program.

Suppose a revision retains two required reviews but lets any member read content. The approval result in `decision_delta` remains `same_in_model`. The [field comparison](../../tools/cli/src/advice/comparison.rs) produces a separate `document_delta` with this witness.

```json
{"surface":"read","field":"content","input":"member","before":false,"after":true}
```

| What changed | What the comparison reports |
|---|---|
| An omitted email is now retained | ID13 even for encrypted storage. Review the purpose and retention period. |
| A retained address gains a different purpose | ID14 when the new purpose is contact, login or recovery. |
| A previously denied draft can now pass the approval rule | PUB07 even if the change also rejects some formerly allowed drafts. |
| An additional role can read a field | DOC03 and each affected field and role. Owners always see all fields. |
| SQL can see status in plaintext | DOC04 even if the API already allows members to read status. |
| An empty string or a single space changes a vote | A text witness per changed field. Hold the other field at `"x"`. |
| An earlier identity, publication or document section disappears | SPEC01 and `removed_sections`. Comparing a document to a missing declaration gives `insufficient`. |

Use `aivk advise NEW --against OLD --strict --json` with an independently supplied baseline. Match `baseline_revision` and `revision` against the two reviewed specification digests. The six comparison warnings block strict review. An intentional tightening still appears in the witnesses. [These tests](../../tools/cli/tests/review_delta.rs) check both directions. A standalone review or `derive` has no baseline and cannot detect what was removed. Neither comparison validates a running service or establishes that two identity policies are equivalent.

```sh
bin/aivk teach --document --access --vote
bin/aivk derive examples/review
bin/aivk derive examples/review --change "Require 3 approvals."
```

A draft has two eligible reviews. The earlier threshold allows a new publication. Three required approvals deny it. A committed request is a separate case and keeps its receipt. [The generator](../../tools/cli/src/derive.rs) accepts only a controlled quorum change in English or Spanish with an integer from 1 to 64. Other deltas require explicit changes to the specification and a new review. The free-text requirement is retained as evidence. The preview reports `requirement_interpreted=false`.

## Keep a quorum change in scope

The [offline control](../../tools/cli/tests/revision_scope.rs) uses a temporary copy of the reviewed product. It turns off `status_exp` so members can read status while SQL sees no document fields. The approved change raises the minimum from two to three. Five proposals pass standalone strict review and verify under their own revisions. Only one preserves every existing read and the SQL projection.

```sh
cargo test --locked --offline -p aivlang --test revision_scope
```

| Proposal with three approvals | Strict comparison against the same baseline | Storage layout |
|---|---|---|
| Keep all field permissions | Pass | Unchanged |
| Let members read content | DOC03 | Unchanged |
| Expose status to SQL | DOC04 | Changed |
| Allow both disclosures | DOC03 and DOC04 | Changed |
| Restrict content to owners | Pass, with a witness for lost editor access | Unchanged |

The warnings block strict comparison with S003. Check the witnesses even on success. A substituted baseline can produce the same quorum delta. With the original baseline and approved revision pinned, `derive --verify` rejects each altered manifest with S004 even after copying the approved `decision.json`. Restoring the two-vote manifest also fails. Restoring the approved three-vote manifest preserves editor access.

The [Aiv oracle](../../tools/cli/tests/fixtures/revision_scope.aivl) covers 256 vote combinations including duplicates, owner, author, non-editor and stale votes. All five compiled policies deny 48 previously allowed combinations, retain 40 and admit none previously denied. The [OTP probe](../../tools/cli/tests/fixtures/revision_scope.escript) checks the generated review gate, role filters and SQL parameters in memory. It starts no listener and tests neither database execution nor committed receipts.

## When a higher quorum also weakens approval

Suppose one current vote used to suffice. The new specification requires two votes but accepts votes on an earlier revision. A single current vote now fails. Two old votes now pass. Reporting only the first difference would hide the new authorization.

`decision_delta.direction` can be `relaxed`, `tightened` or `mixed` when behavior changes. For a mixed change, read both the original `witness` with its `before` and `after` results and the second case under `opposite`. The stale-vote error PUB02 blocks this example even in normal review. PUB07 identifies the new authorization relative to the earlier policy. The [exhaustive check](evidence.md#checking-both-directions-of-an-approval-change) covers the declared voting model.

`email_delta` compares only the declared retention mode and the stated purpose. It never needs a real address. A change from omission to encrypted storage adds a data collection decision. Switching from contact to recovery changes what the address can do. Removing a field from a specification does not erase existing data. The comparison cannot verify retention periods, provider behavior or an actual deletion.

## Empty and blank text

The original profile requires `nonempty_title = true` and `nonempty_content = true`. A single space is nonempty. The preview exposes `text_boundary` with that input in each field while the other field holds `"x"`. This witness describes the text predicate. It does not confer authority to write or publish.

To reject whitespace-only titles and content, add the following line under `[document]`.

```toml
reject_blank = ["title", "content"]
```

Choose a single field if the two rules differ. The default empty list preserves earlier behavior. Unknown and duplicate field names fail. The [generator](../../tools/cli/src/derive.rs) uses `text.nonblank` on selected fields. The [runtime](../../packages/json/aiv_json.erl) stops at the first scalar outside a fixed set of 25 whitespace characters. A nonbreaking space (U+00A0) and an em space (U+2003) alone fail. A zero-width space (U+200B) or byte order mark (U+FEFF) still passes. Visibility and normalization require separate rules. Accepted text retains its original bytes. Changing the predicate requires a new approval. The typed record shape stays the same.

With both fields selected the generator emits this rule.

```aiv
main next = text.nonblank(next.title) && text.nonblank(next.content)
```

Use `aivk discover review.main service --args next.title --to Bool` to find the predicate when the generated service imports `aiv/text`. See the [independent cases](evidence.md#what-counts-as-text).

**Deployment boundary.** Changing the vote updates the artifact and revision. It leaves access and storage compatibility intact. Verify the approved service and retire earlier writers before relying on the new condition. Existing processes can still enforce the earlier vote. Replays of committed requests retain their original receipts.

## Pin and verify a change

The [Kit source fingerprint](reference.md#which-kit-issued-a-ticket) invalidates earlier generation approvals. The specification digest, approved revision, generated artifact, policy and storage layout answer different questions. A stale revision can refer to an identical generated program. Review the current compiler and inputs before renewing a pin.

Review the preview, including its access report, rule, operation, witness and external obligations. Give the controller the approved revision separately. The following commands assume it supplies `APPROVED_REVISION` and a trusted parent for the new directory. Use exactly the same change string and service role as in the preview.

```sh
bin/aivk derive examples/review --change "Require 3 approvals." --revision "$APPROVED_REVISION" --output service
bin/aivk check service
bin/aivk derive examples/review --change "Require 3 approvals." --revision "$APPROVED_REVISION" --verify service
```

The generated service contains a manifest, two Aiv sources and `decision.json`. The manifest fixes the type of the single parameter. The resulting rule is small.

```aiv
main next = next.title != "" && next.content != ""
```

[Verification](../../tools/cli/tests/advice.rs) checks the source evidence, generated rule and domain, semantic manifest and absence of additional application modules or infrastructure. It tolerates ordinary TOML comments. Changing prose invalidates the approval even when the executable stays identical. The checked-in example uses a three-argument protocol vote to test another supported form. It is not the generated directory.

A matching digest alone cannot prove that the interpretation was correct. A service can meet the structured decisions and contradict the original request. Keep the approved pin, behavior cases, actual identity issuer and grant directory outside the author's write access. Verify the observable write, denials, retry receipt and [local delivery](dispatch.md) before calling the change accepted.
