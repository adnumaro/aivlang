# Readiness for 0.2.0

**Independent acceptance remains open.** The [workspace version](../../Cargo.toml) identifies the compiler build. Edition 4 selects the language rules. The [roadmap](roadmap.md) groups work by outcome and allows parallel development. Work on autonomous changes can begin while 0.2 remains under review.

## What closes 0.2

The [0.2 exit test](roadmap.md#0-2-authority-and-acceptance) requires the issuer, approved policy and acceptance cases to stay outside the author's write access. Reject omitted writes, a substituted target, widened authority and false success after denial. Accept equivalent policy representations within the declared comparison. If a valid receipt disagrees with observed history, stop delivery and preserve the discrepancy for review.

| Question | Existing evidence | Still open |
|---|---|---|
| Can the evaluator reject the wrong behavior? | The [public observer](evidence.md#testing-the-observer) checks HTTP responses, private outcomes and encrypted history. A missing rule passed the first 11 steps. A new case caught it. | Repeat on an unseen change under independent control. Include a plausible implementation that passes generated checks but contradicts the request. |
| Did the approved program serve the request? | The [runner](../../tools/cli/tests/observer/mod.rs) checks pinned program and case bytes. [Operator evidence](../../tools/cli/src/assurance.rs) records requested checks at one point in time. | Bind the decision to the exact compiler, deployed program, target and approving authority. A matching digest alone cannot establish approval. |
| Are equivalent permissions preserved? | [Grouped reads](evidence.md#grouping-read-approvals) reproduce the approved field map. [Projection tests](../../tools/cli/tests/projection_grants.rs) reject stale grants after changes. | Demonstrate both acceptance of equivalent forms and rejection of expanded access on the candidate. Keep SQL exposure separate. |

The [publication commitments](specification.md#keep-the-original-acceptance-criteria) still govern the example. The [pending cases](specification.md#cases-to-keep-pending) describe ways to test them.

| Commitment | Existing evidence | Still open |
|---|---|---|
| PUB-01 · Current approvals | [Local activation](access.md#activate-a-directory) orders grant changes against writes. | Define the revocation cutoff during issuer delay and disconnection. Verify stable, non-reassigned identities. |
| PUB-02 · One publication | The [two-request race](../../tools/cli/tests/access_postgres.rs) uses one editor and one host. | Race distinct eligible editors across hosts. Check lost replies, restart, retry and overlapping policy changes against the ledger and inbox. |
| PUB-03 · Recoverable notification | [Dispatch](dispatch.md) recovers a local marker from the committed publication. | Verify delivery per eligible follower, excluding late followers and subsequent opt-outs. Exercise an outage and a lost acknowledgement. |

## Verify a candidate

Before the repository layout changed, `b4d4294` passed 4,419 tests with 38 ignored. The Kit and transition accounted for 715 passes, the inherited compiler core and supporting crates for 3,704. Recheck the exact candidate from a clean checkout and record its counts separately.

```sh
just build
just aiv-check acceptance offline
just bench-check cold-check
just docs docs-check test
just observe
```

The author checks replay saved attempts. The [PostgreSQL runner](../../packages/postgres/test.sh) needs a disposable database for the workspace suite. The separate public calibration uses Docker. Follow the [observer protocol](../../bench/observer/README.md) to freeze the artifact before revealing independently held cases. Keep release authority separate from the author. Check the [book inventory](README.md) for private data and attach the generated HTML and matching checksum to the GitHub preview.

## Starting 0.3.0-dev.x

**Recommendation.** Keep the 0.2 candidate fixed during acceptance. Use the first 0.3 development build for a measurable advance on an unseen requirement and its revision. Record first-pass failures, guidance, repairs and total cost separately.

The [0.3 exit test](roadmap.md#0-3-autonomous-changes) includes an unannounced change, a revised quorum and a reply to a reopened view. Require a plan, checked implementation, tests, formatted artifact and observations for each requirement. Business clarification is allowed. Manual code repair disqualifies the run. Independent acceptance must reject behavior that contradicts the request.
