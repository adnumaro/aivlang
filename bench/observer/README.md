# Guarded review observer

This is a fixed profile for [the review application](../../examples/review/aiv.toml). Run `just observe` from the repository root with the [PostgreSQL prerequisites](../../README.md#run-a-postgresql-service) and Docker. It creates a fresh loopback PostgreSQL 19 cluster even when the shell has a different database configured. The [public calibration](public.jsonl) is visible to the author. A successful calibration says nothing about hidden requirements.

For a signed decision, use [independent acceptance](../../docs/research/independent.md). It builds a candidate copy with the release compiler, pins the evaluator executable and target before reveal, and verifies a separately signed decision before delivery. The following two-digest protocol remains available for calibration.

## Freeze before revealing cases

1. Agree on a requirement and fixture. Record every clarification with the requirement. A separate observer commits to the SHA-256 of the UTF-8 JSONL bytes and supplies the case count. No user data, passwords, bearer values or real service URLs belong in a trial.
2. With the cases still hidden, fix the source revision, evaluator, compiler and exact service artifact. Record predictions, tool use, attempts and billed cost if available. Use a fresh checkout for the release candidate. Keep the executable from this build.

```sh
just build
bin/aivk build examples/review
git rev-parse HEAD
shasum -a 256 bin/aivk examples/review/build/document.escript
```

3. After the observer reveals the file, pass the **previously recorded** program digest and plaintext case digest in that order. Keep the reveal outside the repository. Only run trusted, locally built artifacts. A hash provides an identity check. It cannot establish authorship, confidentiality or isolation from another process under the same account.

```sh
just observe "$REVEALED_JSONL" "$PROGRAM_SHA256" "$CASES_SHA256"
```

The [runner](../../tools/cli/tests/observer/mod.rs) verifies the program before reading the cases. It copies the committed bytes into its temporary directory, uses one package for all cases and runs each service against a newly deployed empty ledger. The Kit used for test administration is the Cargo test binary. Its digest is reported separately from the service artifact. New builds need not have identical archive bytes. A custom file requires both digests. The default public path instead builds a temporary copy of the example.

## JSONL v1

Each line has a unique `case` label, a nonempty `why` tied to the requirement and a nonempty `steps` array. At most 64 cases, 128 steps per case and 1 MiB per file. Use synthetic labels, since case labels appear in reports. Unknown fields, duplicate object keys and unsupported steps invalidate the run.

- Use `as` with `alice` (owner), `bob` (editor) or `reader` (member). Keys are `a`, `b` or `c`. The pinned directory grants approval to the first revision from Bob and Cam. Only the operator can change it. External issuer operations are outside the profile.
- `{"do":"revoke","as":"reader","key":"a","role":"member","expect":"applied"}` removes one membership. Use `grant` to restore it. Only `reader` and `member` are supported. Membership starts enabled on all three keys. A redundant operation invalidates the case. Each change uses the operator, preserves the token and checks the new epoch, active directory fingerprint and unchanged ledger. `of` still counts all steps from zero, including these changes.
- A `write` carries `id`, `key`, `version` and `value` with the string fields `title`, `content` and `status` (`Draft` or `Published`). A `publish` carries `id`, `key` and `version`. A `read` carries only `key`. Use `do` for the operation name.
- Every step has `expect`. Use `commit` for a new receipt, `replay` for an existing receipt, `value` for a read, `absent` for an empty record or `denied` for the opaque guarded refusal. For `replay` and `value` set `of` to the zero-based index of an earlier committed step on that record. For a partial `value` add `fields` listing exactly the keys the observer expects. Without it the entire document is required.

## Check that the cases discriminate

`member_restore` removes one membership while keeping the token, user and running host. A refusal on `a` alone could be explained by accidentally removing the user altogether. An authorized read of the empty `b` must still succeed. Reinstatement must recover the original two-field projection on `a`. After both changes the grant epoch must be three and the ledger must still contain one draft.

The first 11 steps missed a real omission. A copy of the three-argument Aiv rule with ` || next.content == ""` removed passed both initial cases. The `required_content` case now holds the actor, title, key and version fixed. It changes the body, checks that the failed proposal is absent and retries with valid content under the same request ID. The incomplete service fails at the first step of that case. The dev.16 reference passed these 14 steps.

To repeat this control, work in a disposable checkout of this revision. Build and pin the unmodified example. Then build the changed vote in a separate copy with the same manifest. Record both artifacts before running the same cases. Compare `just observe` with explicit file and digest arguments for each package. Keeping the first two lines of `public.jsonl` reconstructs the earlier case set. Keep both trials. These are deliberate public controls, outside the score of any independent author.

## Acceptance boundary

The harness sends one operation at a time. Only the credential and wire request go to the server. [Expected outcomes](../../tools/cli/tests/observer/cases.rs) stay in the test process. Compare the exact HTTP response and one private trace with the difference between complete ordered sets of encrypted ledger rows. A commit must append one revision, keep every prior row unchanged, expose only the status and survive an immediate owner read and retry. Even if the case ends at that receipt, these probes are mandatory. Other operations must leave every row unchanged.

For reads a `403` requires a private `denied` event. For writes or publication a `403` may also match a `reject` or `invalid` event. This profile does not distinguish *why* the product required a refusal. A stale directory, unavailable service, unknown outcome or missing trace cannot satisfy it. The final `audit --deep --active` must confirm the count, SQL exposure, grant epoch and match to the local file. Unexpected exits, extra events, transport errors or missing reports invalidate the run. Require a zero command exit **and** a complete successful report. Preserve the first failure for each case. Classify disagreements independently as an implementation defect, case defect or requirement ambiguity before repairing anything.

The four cases do not measure simultaneous requests, external delivery, model tokens, recovery across a restart or third-party identity. The SQL observer has privileged access to this disposable fixture. Never deploy it as a production endpoint.
