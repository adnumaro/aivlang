# Release record for 0.2.0

The [0.2 exit test](roadmap.md#0-2-authority-and-acceptance) applies to a guarded review service. The [release assets](https://github.com/adnumaro/aivlang/releases/tag/v0.2.0) identify the exact revision, reported observations, checks and exclusions. Verify these alongside the book digest. Historical results cannot approve a rebuild. That release uses edition 4 of the language by default.

## What closes 0.2

The author received one [brief](https://github.com/adnumaro/aivlang/blob/v0.3.0-dev.3/bench/acceptance-020/brief.txt) and returned a [vote](https://github.com/adnumaro/aivlang/blob/v0.3.0-dev.3/bench/acceptance-020/submission.aivl) for the existing example. The proposal rejects identical title and body except for an exact match on `Index`. A separate evaluator fixed six cases and 28 steps before authoring. The [trial record](../../bench/acceptance-020/README.md) preserves the commitments, scope, token counts, budget and first answer.

| Decision | Required observation | Boundary |
|---|---|---|
| Accept the intended change | The [operator](independent.md) verifies the approved compiler, evaluator, policy, authority, exact service, namespace, responses and committed effects. The unchanged baseline and the version missing the exception must fail. | Independent roles in a controlled trial. A signature attests to approval of that service run. It does not certify every possible program or a production rollout. |
| Reject a false claim | Omitted writes, target substitution, wider reads or SQL exposure, and false success after denial block acceptance. Retain the discrepancy. Equivalent approved projections must pass. | Compare declared fields and SQL exposure separately. The [public calibration](evidence.md#testing-the-observer) is a replay. |
| PUB-01 · Current approvals | [Online issuer](issuer.md) checks current approvals and stable subjects. Observe delayed revocation and loss of the issuer during a blocked request. | Fresh namespace, trusted issuer and a common PostgreSQL primary. No proof of human identity. |
| PUB-02 · One publication | [Independent listeners](publication.md) race different editors and command IDs, reverse the policy order, lose the reply and restart. Inspect the ledger and local inbox. | One winning transition. A timeout alone cannot tell the caller whether a commit happened. |
| PUB-03 · Recoverable notification | [Recipient inboxes](followers.md) survive receiver downtime and an acknowledgement loss. Exclude late joins and withdrawals. | In-app delivery on the same primary. No guarantee about email, push, attention or sustained queue growth. |

Read the [original commitments](specification.md#keep-the-original-acceptance-criteria). These are separate experiments. The blind vote, issuer cutoff, publication race and follower delivery each have their own fixtures.

## Upgrade an existing service

Build all readers and writers from the same revision before accepting new publications. New encrypted frames preserve publication intent. A historical `Published` value without that evidence is readable but cannot be treated as a protected publication for replay or follower dispatch. Check [compatibility](followers.md) before upgrading. Keep existing local identity namespaces local. Provision a fresh namespace for the online issuer. Regenerate infrastructure and renew approvals that include the Kit identity.

## Verify a candidate

Before the repository layout changed, `b4d4294` passed 4,419 tests with 38 ignored. The Kit and transition accounted for 715 passes, the inherited compiler core and supporting crates for 3,704. Recheck the exact candidate from a clean checkout and record its counts separately.

```sh
just build console-kit native-kit javascript-kit
just workspace-check console-test
just aiv-check acceptance offline
just javascript-check
just cold-check escapes
just guide-live guide-check
just docs
just release-check
just delivery-check publication-check external-check
just observe
just push-check UPSTREAM
```

`release-check` runs `docs-check`, `targets-check`, `page-check` and `test` in order. It stops at the first failure. The target comparison runs on OTP and Linux ARM64. The page tests need Chromium and loopback sockets. Run this check without the publication list and leave `AIVK` unset to use the candidate's native Kit.

`javascript-check` selects a browser client. `offline` compiles neither the native Kit nor its tests. `escapes` prints one line for each Kit, as `133 closed, 4 open, 1 groups skipped`, and passes with open cases. Compare both lines with those of the version before: a release closes cases or adds new ones, and an old case that opens again stops it. `guide-live` is for a new version, and `push-check` for the push itself.

`cold-check` compares two decisions with independent references. The old author trials [replay from their tag](../../bench/README.md#replay-an-old-trial). The [PostgreSQL runner](../../packages/postgres/test.sh) needs a disposable database for the workspace suite. The separate public calibration uses Docker. Follow the [observer protocol](../../bench/observer/README.md) to freeze the artifact before revealing independently held cases. Keep release authority separate from the author. Check the [book inventory](README.md) for private data and attach the generated HTML and matching checksum to the GitHub release.

## What the workspace rehearsal covered

The server Kit built from `64a7211` passed the [public calibration](../../bench/observer/public.jsonl) on a fresh PostgreSQL 19 cluster. Review, reset, required content and membership restoration accounted for 8, 3, 3 and 7 steps respectively. All four cases were known in advance. This run cannot establish independent acceptance.

In disposable copies of that revision, changing only the workspace version and resolving offline initially moved the compiler's `itertools` dependency from 0.16.0 to 0.14.0. Updating the 12 version-inheriting workspace entries together with the manifest kept all other lockfile bytes intact. `cargo metadata --locked --offline --format-version 1` accepted both proposed versions. When starting from a stable number, select lockfile records by package identity to avoid changing unrelated packages that share the same number.

For both `0.2.0` and `0.3.0-dev.1`, the book generator rejected a stale status header and passed generation and verification after updating the headers in those copies. This tested version consistency only. That rehearsal produced no release or tag.

## Promote a verified revision

These steps describe the 0.2.0 release. For the current process follow [Official publication checks](../../AGENTS.md#official-publication-checks).

Record the exact revision and profile with each observation.

1. Select the feature set and freeze a candidate. Assign independent owners for the issuer, approved policy, hidden cases and release decision. Preserve any failed attempts. A successful public replay alone cannot close acceptance.
2. Set `workspace.package.version` for the intended build and refresh the [lockfile](../../Cargo.lock) without unrelated dependency updates. Keep upstream crate versions. Regenerate infrastructure with the matching Kit. The [loader](../../packages/postgres/src/lib.rs) rejects other generator versions. Renew scoped approvals against the new source identity.
3. Give the candidate its own changelog entry. Update the briefing, status, roadmap, reference, access guide, README and Linux examples. Preserve earlier evidence and versioned links. Build the book, inspect its inventory and verify the matching checksum.
4. Repeat the checks above on the exact candidate. Run the pinned adapter checks and exercise the Linux profiles on each architecture claimed. Record untested targets separately. Run the independent acceptance cases against that artifact. Recheck after changes to the candidate.
5. Only after approval, tag the verified revision as `vVERSION`, publish the matching notes, book and checksum and verify the downloaded assets. Keep earlier preview tags intact.

## Starting 0.3.0-dev.x

The stable tag pins the [published checks and signed observation](https://github.com/adnumaro/aivlang/releases/tag/v0.2.0). The [first development exercise](../../bench/revision/README.md) applied an unannounced revision to a publication decision and a reopened view. Its results are separate from release acceptance.

For each further trial, freeze the requirement, oracle, mutation controls and cost budget before the first attempt. Report source tokens independently of tool calls, retries, elapsed time and total cost. Treat the first unseen change as a milestone within 0.3.

The [0.3 exit test](roadmap.md#the-complete-audit) includes an unannounced change, a revised quorum and a reply to a reopened view. Require a plan, checked implementation, tests, formatted artifact and observations for each requirement. Business clarification is allowed. Manual code repair disqualifies the run. Independent acceptance must reject behavior that contradicts the request.
